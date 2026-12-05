//! Isolated Testnet functional qualification scenario (`v2.0.0 | THE AWAKENING`, A07).
//!
//! Uses ONLY non-production Testnet/controlled transports (`!venue.is_production_venue()`),
//! shared precision rounding, shared `ExecutionEngine` + `Aegis` reservations, native
//! `reduce_only` protective stops with read-back + safe replace, simulated restart/reconciliation,
//! reduce-only close, and final zero-residual-exposure verification.
//! Failure or residual exposure emits an honest `scenario_passed=false` artifact and returns `Err`.

use crate::adapters::VenueAdapter;
use crate::aegis::{Aegis, RiskLimits};
use crate::config::AppConfig;
use crate::core::engine::Engine;
use crate::core::{OrderIntent, Side};
use crate::execution::ExecutionEngine;
use crate::portfolio::PortfolioManager;
use crate::protective_orders::ProtectiveOrderSpec;
use crate::settlement::SettlementStore;
use crate::storage::Storage;
use crate::trusted_evidence::{TrustStore, TrustedEvidenceKind};
use anyhow::{ensure, Context, Result};
use chrono::Utc;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestnetScenarioParams {
    pub account: String,
    pub signer: String,
    pub symbol: String,
    pub requested_max_notional_usd: f64,
    pub trust_fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestnetQualifyReport {
    pub environment: String,
    pub executed_mutations: bool,
    pub wallet: String,
    pub signer: String,
    pub symbol: String,
    pub equity_usd: f64,
    pub requested_notional_usd: f64,
    pub min_notional_usd: String,
    pub entry_fill_verified: bool,
    #[serde(default)]
    pub expected_fill_qty: Option<Decimal>,
    #[serde(default)]
    pub observed_entry_qty: Option<Decimal>,
    #[serde(default)]
    pub observed_close_qty: Option<Decimal>,
    pub stop_readback_verified: bool,
    pub stop_replace_verified: bool,
    pub restart_reconciliation_verified: bool,
    pub close_verified: bool,
    pub stop_cancel_verified: bool,
    #[serde(default)]
    pub zero_residual_orders: bool,
    pub zero_residual_exposure: bool,
    #[serde(default)]
    pub verified_net_settlement_usdc: Option<Decimal>,
    #[serde(default)]
    pub verified_settlement_qty: Option<Decimal>,
    #[serde(default)]
    pub settlement_hold_reason: Option<String>,
    pub scenario_passed: bool,
    pub failure_reason: Option<String>,
}

#[cfg(any(feature = "desktop", test))]
pub(crate) fn parse_proof_budget(input: &str) -> Result<f64> {
    let max_notional = input
        .trim()
        .parse::<f64>()
        .context("Enter a numeric Testnet proof budget in USD")?;
    validate_proof_budget(max_notional)?;
    Ok(max_notional)
}

pub(crate) fn validate_proof_budget(max_notional: f64) -> Result<()> {
    ensure!(
        max_notional.is_finite() && max_notional > 0.0 && max_notional <= 50.0,
        "Testnet proof budget must be positive and at most $50"
    );
    Ok(())
}

#[cfg(test)]
#[test]
fn proof_budget_preserves_small_caps_and_rejects_invalid_inputs() {
    assert_eq!(parse_proof_budget(" 10.25 ").unwrap(), 10.25);
    assert_eq!(parse_proof_budget("50").unwrap(), 50.0);
    for invalid in ["", "unknown", "NaN", "inf", "0", "-1", "50.01"] {
        assert!(parse_proof_budget(invalid).is_err(), "{invalid}");
    }
}

pub(crate) fn size_proof_entry(
    constraints: &crate::execution_recovery::InstrumentOrderConstraints,
    mid: f64,
    budget: Decimal,
) -> Result<(Decimal, Decimal)> {
    let limit_px = Decimal::try_from(mid * 1.005).context("invalid Testnet mark")?;
    constraints
        .fit_entry_budget(limit_px, budget, budget, Decimal::ONE)
        .context("No precision-valid entry fits the Testnet proof budget including estimated fees")
}

fn matching_proof_fills<'a>(
    fills: &'a [crate::ledger::ExchangeFill],
    intent: &'a OrderIntent,
    receipt: &crate::core::OrderResult,
) -> impl Iterator<Item = &'a crate::ledger::ExchangeFill> {
    let order_id = receipt
        .venue_order_id
        .as_deref()
        .and_then(|id| id.parse::<u64>().ok());
    let expected_side = if intent.side.is_buy() {
        crate::ledger::FillSide::Buy
    } else {
        crate::ledger::FillSide::Sell
    };
    fills.iter().filter(move |fill| {
        fill.symbol.eq_ignore_ascii_case(&intent.symbol)
            && fill.side == expected_side
            && fill.timestamp_ms >= intent.created_at.timestamp_millis().saturating_sub(10_000)
            && fill.quantity > Decimal::ZERO
            && order_id.map_or_else(
                || fill.client_order_id.as_deref() == Some(intent.id.as_str()),
                |id| fill.order_id == id,
            )
    })
}

fn confirmed_fill_quantity(
    fills: &[crate::ledger::ExchangeFill],
    intent: &OrderIntent,
    receipt: &crate::core::OrderResult,
) -> Decimal {
    let mut seen = BTreeSet::new();
    matching_proof_fills(fills, intent, receipt)
        .filter(|fill| seen.insert(fill.fill_id.as_str()))
        .map(|fill| fill.quantity)
        .sum()
}

async fn settle_proof_fills<'a>(
    venue: &dyn VenueAdapter,
    symbol: &str,
    fills: impl Iterator<Item = &'a crate::ledger::ExchangeFill>,
    expected_qty: Decimal,
) -> Result<(Decimal, Decimal)> {
    let mut settlement = crate::settlement::SettlementEngine::new();
    let mut first_ms = i64::MAX;
    let mut last_ms = 0;
    for fill in fills {
        settlement.ingest_fill(fill.clone(), Some("testnet_qualify"))?;
        first_ms = first_ms.min(fill.timestamp_ms);
        last_ms = last_ms.max(fill.timestamp_ms);
    }
    ensure!(first_ms <= last_ms, "no proof fills to settle");
    let coverage_end = last_ms.saturating_add(1);
    let funding = match venue.fetch_account_funding(first_ms, coverage_end).await {
        Ok(funding) => funding,
        Err(_) => {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            venue
                .fetch_account_funding(first_ms, coverage_end)
                .await
                .context("read proof funding after retry")?
        }
    };
    for payment in funding.iter().filter(|payment| {
        payment.symbol.eq_ignore_ascii_case(symbol)
            && (first_ms..=last_ms).contains(&payment.timestamp_ms)
    }) {
        settlement.ingest_funding(payment.clone())?;
    }
    settlement.record_funding_coverage(crate::settlement::FundingCoverageWindow {
        symbol: symbol.to_owned(),
        start_ms: first_ms,
        end_ms: coverage_end,
        complete: true,
    })?;
    let trades = settlement.settle_all()?;
    let mut verified_qty = Decimal::ZERO;
    let mut verified_net = Decimal::ZERO;
    for trade in trades {
        if trade.status == crate::settlement::SettlementStatus::VerifiedSettled {
            if let Some(net) = trade.verified_net_pnl_usdc {
                verified_qty += trade.qty;
                verified_net += net;
            }
        } else {
            anyhow::bail!("proof settlement held: {:?}", trade.holds);
        }
    }
    ensure!(
        verified_qty == expected_qty,
        "verified settlement quantity {verified_qty} differs from proof quantity {expected_qty}"
    );
    Ok((verified_qty, verified_net))
}

#[cfg(test)]
#[test]
fn proof_fill_evidence_matches_side_and_ignores_duplicate_or_unrelated_fills() {
    use crate::ledger::{ExchangeFill, FillSide, PnlConvention};
    let intent = OrderIntent {
        id: "proof-close".into(),
        venue: "hyperliquid".into(),
        symbol: "BTC".into(),
        side: Side::Short,
        size: 1.0,
        limit_price: None,
        reduce_only: true,
        stop_price: None,
        take_profit: None,
        source_signal: None,
        created_at: Utc::now(),
    };
    let receipt = crate::core::OrderResult {
        intent_id: intent.id.clone(),
        accepted: true,
        venue_order_id: Some("7".into()),
        filled_size: 1.0,
        avg_fill_price: Some(60_000.0),
        message: String::new(),
    };
    let fill = ExchangeFill {
        fill_id: "partial".into(),
        order_id: 7,
        client_order_id: None,
        symbol: intent.symbol.clone(),
        side: FillSide::Sell,
        quantity: Decimal::new(5, 1),
        price: Decimal::from(60_000),
        closed_pnl_usdc: None,
        pnl_convention: PnlConvention::BeforeFees,
        fee: None,
        timestamp_ms: intent.created_at.timestamp_millis(),
    };
    let wrong_order = ExchangeFill {
        order_id: 8,
        ..fill.clone()
    };
    let wrong_side = ExchangeFill {
        side: FillSide::Buy,
        ..fill.clone()
    };
    let fills = [wrong_order, wrong_side, fill.clone(), fill.clone()];
    assert_eq!(
        confirmed_fill_quantity(&fills, &intent, &receipt),
        fill.quantity
    );
    let buy = OrderIntent {
        side: Side::Long,
        ..intent
    };
    assert_eq!(
        confirmed_fill_quantity(&fills, &buy, &receipt),
        fill.quantity
    );
    assert_eq!(confirmed_fill_quantity(&[], &buy, &receipt), Decimal::ZERO);
}

pub async fn run_testnet_scenario(
    params: &TestnetScenarioParams,
    venue: Arc<dyn VenueAdapter>,
    work_dir: &Path,
    trust_store: &TrustStore,
    out_artifact: Option<&Path>,
) -> Result<TestnetQualifyReport> {
    ensure!(
        !venue.is_production_venue(),
        "Testnet qualification refused: venue is ProductionMainnet"
    );
    validate_proof_budget(params.requested_max_notional_usd)?;
    let constraints = venue.instrument_constraints().await?;
    let c = constraints
        .get(&params.symbol)
        .with_context(|| format!("missing Testnet constraints for {}", params.symbol))?;
    let req_ntl = Decimal::try_from(params.requested_max_notional_usd)
        .context("invalid requested_max_notional_usd")?;
    ensure!(
        req_ntl >= c.min_notional_usd && req_ntl <= Decimal::from(50u32),
        "requested max_notional_usd {} rejected (must be in [{}, 50]; never clamped upward)",
        req_ntl,
        c.min_notional_usd
    );

    let baseline_orders = venue.open_exchange_orders().await?;
    ensure!(
        !baseline_orders.iter().any(|order| order.symbol.eq_ignore_ascii_case(&params.symbol)),
        "Testnet proof cannot start while {} already has a resting order. Verify the order before retrying.",
        params.symbol
    );
    let baseline_pos = venue.open_positions().await?;
    ensure!(
        !baseline_pos
            .iter()
            .any(|p| p.symbol.eq_ignore_ascii_case(&params.symbol) && p.size.abs() > 1e-12),
        "disposable Testnet wallet already has an open {} position; clean baseline required",
        params.symbol
    );
    let baseline_stops = venue.list_protective_stops().await?;
    ensure!(
        !baseline_stops
            .iter()
            .any(|stop| stop.symbol.eq_ignore_ascii_case(&params.symbol)),
        "Testnet proof cannot start while {} already has a protective stop. Verify the previous position and stop before retrying.",
        params.symbol
    );

    std::fs::create_dir_all(work_dir)?;
    let db_path = work_dir.join("testnet_qualify.db");
    let storage = Storage::open(&db_path)?;
    storage.migrate()?;
    storage.bind_trading_account(&params.account, false)?;

    let equity = venue.account_equity_usd().await?;
    let eq_dec = Decimal::try_from(equity).unwrap_or(Decimal::ZERO);
    ensure!(
        eq_dec >= req_ntl,
        "Testnet account equity {} insufficient for bounded test notional {}",
        eq_dec,
        req_ntl
    );

    let snap = venue.snapshot(&params.symbol, 4).await?;
    let (limit_px, order_qty) = size_proof_entry(c, snap.mid, req_ntl)?;

    let limits = RiskLimits {
        max_total_exposure_ratio: Decimal::new(90, 2),
        max_market_notional: Decimal::from(100u32),
        max_leverage: Decimal::from(5u32),
        max_drawdown_ratio: Decimal::new(50, 2),
        max_snapshot_age_ms: 30_000,
    };
    let aegis = Aegis::new(storage.clone(), &params.account, limits)?;
    let mut exec = ExecutionEngine::new(storage.clone(), true).with_authority(aegis, 100.0)?;
    let mut portfolio = PortfolioManager::new(storage.clone());

    let started_ms = Utc::now().timestamp_millis();
    let buy_intent = OrderIntent {
        id: uuid::Uuid::new_v4().to_string(),
        venue: venue.kind().as_str().to_string(),
        symbol: params.symbol.clone(),
        side: Side::Long,
        size: order_qty.to_f64().unwrap_or(0.0),
        limit_price: Some(limit_px.to_f64().unwrap_or(snap.mid * 1.005)),
        reduce_only: false,
        stop_price: Some(snap.mid * 0.96),
        take_profit: Some(snap.mid * 1.05),
        source_signal: Some("testnet_qualify".into()),
        created_at: Utc::now(),
    };

    let mut report = TestnetQualifyReport {
        environment: "HyperliquidTestnet".into(),
        executed_mutations: true,
        wallet: params.account.clone(),
        signer: params.signer.clone(),
        symbol: params.symbol.clone(),
        equity_usd: equity,
        requested_notional_usd: params.requested_max_notional_usd,
        min_notional_usd: c.min_notional_usd.to_string(),
        entry_fill_verified: false,
        expected_fill_qty: None,
        observed_entry_qty: None,
        observed_close_qty: None,
        stop_readback_verified: false,
        stop_replace_verified: false,
        restart_reconciliation_verified: false,
        close_verified: false,
        stop_cancel_verified: false,
        zero_residual_orders: false,
        zero_residual_exposure: false,
        verified_net_settlement_usdc: None,
        verified_settlement_qty: None,
        settlement_hold_reason: None,
        scenario_passed: false,
        failure_reason: None,
    };

    let scenario_res: Result<()> = (async {
        let buy_res = exec.submit(&buy_intent, venue.as_ref()).await?;
        ensure!(
            buy_res.accepted && buy_res.filled_size > 0.0,
            "Testnet IOC entry did not fill: {}",
            buy_res.message
        );
        portfolio.open_from_fill(&buy_intent, &buy_res, Some("testnet_qualify"), None)?;
        storage.finish_intent(&buy_intent.id, "applied", Some(&buy_res))?;

        // Place native reduce_only stop & verify via read-back.
        let filled_dec = Decimal::try_from(buy_res.filled_size).context("invalid filled size")?;
        report.expected_fill_qty = Some(filled_dec);
        let trig_1 = Decimal::try_from((snap.mid * 0.96).max(0.1))?.round_dp(2);
        let stop_1 = ProtectiveOrderSpec {
            cloid: uuid::Uuid::new_v4().to_string(),
            exchange_oid: None,
            symbol: params.symbol.clone(),
            owner_strategy: "testnet_qualify".into(),
            position_side: Side::Long,
            protective_side: Side::Short,
            qty: filled_dec,
            trigger_price: trig_1,
            reduce_only: true,
        };
        let placed_1 = venue.place_protective_stop(&stop_1).await?;
        let stops_after_1 = venue.list_protective_stops().await?;
        ensure!(
            stops_after_1.iter().any(|s| {
                s.symbol.eq_ignore_ascii_case(&params.symbol)
                    && s.reduce_only
                    && (placed_1.exchange_oid.is_some() && s.exchange_oid == placed_1.exchange_oid
                        || s.cloid == placed_1.cloid)
            }),
            "placed native reduce_only stop absent in exchange read-back"
        );
        report.stop_readback_verified = true;

        // Safe stop replace: place stop_2 BEFORE canceling stop_1, verify both, then cancel stop_1.
        let trig_2 = Decimal::try_from((snap.mid * 0.955).max(0.1))?.round_dp(2);
        let stop_2 = ProtectiveOrderSpec {
            cloid: uuid::Uuid::new_v4().to_string(),
            exchange_oid: None,
            symbol: params.symbol.clone(),
            owner_strategy: "testnet_qualify".into(),
            position_side: Side::Long,
            protective_side: Side::Short,
            qty: filled_dec,
            trigger_price: trig_2,
            reduce_only: true,
        };
        let placed_2 = venue.place_protective_stop(&stop_2).await?;
        let matches_replacement = |s: &ProtectiveOrderSpec| {
            s.symbol.eq_ignore_ascii_case(&params.symbol)
                && s.reduce_only
                && s.protective_side == stop_2.protective_side
                && s.qty >= stop_2.qty
                && s.trigger_price == placed_2.trigger_price
                && (placed_2.exchange_oid.is_some() && s.exchange_oid == placed_2.exchange_oid
                    || s.cloid == placed_2.cloid)
        };
        let stops_before_cancel = venue.list_protective_stops().await?;
        ensure!(
            stops_before_cancel.iter().any(matches_replacement),
            "Testnet replacement stop absent or insufficient in read-back; original stop retained"
        );
        venue
            .cancel_protective_stop(&params.symbol, placed_1.exchange_oid, &placed_1.cloid)
            .await?;
        let stops_after_2 = venue.list_protective_stops().await?;
        let still_1 = stops_after_2.iter().any(|s| {
            s.symbol.eq_ignore_ascii_case(&params.symbol)
                && (placed_1.exchange_oid.is_some() && s.exchange_oid == placed_1.exchange_oid
                    || s.cloid == placed_1.cloid)
        });
        ensure!(
            stops_after_2.iter().any(matches_replacement) && !still_1,
            "safe stop replace read-back failed"
        );
        report.stop_replace_verified = true;

        // Simulated restart/reconciliation over the same Testnet SQLite DB.
        let mut rec_cfg = AppConfig::from_embedded_defaults(work_dir)?;
        rec_cfg.live_trading = false;
        rec_cfg.data_dir = work_dir.to_path_buf();
        let mut restart_eng = Engine::new_with_venues(
            rec_cfg,
            storage.clone(),
            vec![Box::new(VenueBox(venue.clone()))],
            vec![params.symbol.clone()],
            false,
            None,
            None,
            None,
            None,
            Some(SettlementStore::open(storage.clone(), &params.account)?),
            constraints.clone(),
            false,
        )
        .await?;
        let rec_rep = restart_eng.reconcile_startup_and_recovery().await?;
        let prot_rep = restart_eng.reconcile_protective_orders().await?;
        ensure!(
            rec_rep.unresolved_holds == 0 && prot_rep.protection_verified,
            "restart reconciliation failed: holds={} protected={}",
            rec_rep.unresolved_holds,
            prot_rep.protection_verified
        );
        report.restart_reconciliation_verified = true;

        // Reduce-only close of ONLY the test position quantity.
        let close_intent = OrderIntent {
            id: uuid::Uuid::new_v4().to_string(),
            venue: venue.kind().as_str().to_string(),
            symbol: params.symbol.clone(),
            side: Side::Short,
            size: buy_res.filled_size,
            limit_price: None,
            reduce_only: true,
            stop_price: None,
            take_profit: None,
            source_signal: Some("testnet_qualify_close".into()),
            created_at: Utc::now(),
        };
        let close_res = exec.submit(&close_intent, venue.as_ref()).await?;
        ensure!(
            close_res.accepted && close_res.filled_size >= buy_res.filled_size - 1e-9,
            "Testnet reduce-only close failed: {}",
            close_res.message
        );

        // The close receipt is provisional. Keep protection in place until
        // independent position read-back confirms that the symbol is flat.
        let positions_after_close = venue.open_positions().await?;
        ensure!(
            !positions_after_close.iter().any(|position| {
                position.symbol.eq_ignore_ascii_case(&params.symbol) && position.size.abs() > 1e-12
            }),
            "Testnet position still open after close receipt; protective stops retained"
        );

        // Cancel remaining test protective stops (stop_2 and/or any replacement placed during restart recovery).
        let active_stops = venue.list_protective_stops().await?;
        let mut cancel_targets: Vec<ProtectiveOrderSpec> = active_stops
            .into_iter()
            .filter(|s| s.symbol.eq_ignore_ascii_case(&params.symbol))
            .collect();
        if cancel_targets.is_empty() {
            cancel_targets.push(placed_2.clone());
        }
        for target in cancel_targets {
            venue
                .cancel_protective_stop(&params.symbol, target.exchange_oid, &target.cloid)
                .await?;
        }
        let stops_final = venue.list_protective_stops().await?;
        let residual_stops = stops_final
            .iter()
            .filter(|s| s.symbol.eq_ignore_ascii_case(&params.symbol))
            .count();
        ensure!(residual_stops == 0, "residual Testnet stops remain");
        report.stop_cancel_verified = true;
        let final_orders = venue.open_exchange_orders().await?;
        ensure!(
            !final_orders.iter().any(|order| order.symbol.eq_ignore_ascii_case(&params.symbol)),
            "Testnet proof found a residual resting order on {}",
            params.symbol
        );

        report.zero_residual_orders = true;

        // Verify zero residual exposure on the symbol.
        let final_pos = venue.open_positions().await?;
        let residual_pos = final_pos
            .iter()
            .any(|p| p.symbol.eq_ignore_ascii_case(&params.symbol) && p.size.abs() > 1e-12);
        ensure!(!residual_pos, "residual Testnet position exposure remains");
        report.zero_residual_exposure = true;
        // Check fill evidence after cleanup so a delayed fill read-back cannot
        // prevent the position and protective orders from being reconciled.
        let mut attempts = 0;
        let fills = loop {
            attempts += 1;
            let snapshot = venue
                .fetch_account_fills(
                    started_ms.saturating_sub(10_000),
                    Utc::now().timestamp_millis().saturating_add(10_000),
                )
                .await;
            match snapshot {
                Ok(fills) => {
                    let entry_qty = confirmed_fill_quantity(&fills, &buy_intent, &buy_res);
                    let close_qty = confirmed_fill_quantity(&fills, &close_intent, &close_res);
                    report.observed_entry_qty = Some(entry_qty);
                    report.observed_close_qty = Some(close_qty);
                    report.entry_fill_verified = entry_qty == filled_dec;
                    report.close_verified = close_qty == filled_dec;
                    if report.entry_fill_verified && report.close_verified {
                        break fills;
                    }
                    ensure!(
                        attempts < 3,
                        "Testnet fills confirmed {entry_qty} entry and {close_qty} close against {filled_dec} expected"
                    );
                }
                Err(error) if attempts == 3 => return Err(error.context("read proof fills after retries")),
                Err(_) => {}
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        };
        let proof_fills = matching_proof_fills(&fills, &buy_intent, &buy_res)
            .chain(matching_proof_fills(&fills, &close_intent, &close_res));
        match settle_proof_fills(venue.as_ref(), &params.symbol, proof_fills, filled_dec).await {
            Ok((quantity, net)) => {
                report.verified_settlement_qty = Some(quantity);
                report.verified_net_settlement_usdc = Some(net);
            }
            Err(error) => report.settlement_hold_reason = Some(crate::telemetry::redact_diagnostic(&format!("{error:#}"))),
        }
        Ok(())
    })
    .await;

    if let Err(ref e) = scenario_res {
        report.failure_reason = Some(format!("{e:#}"));
    }
    report.scenario_passed = scenario_res.is_ok()
        && report.entry_fill_verified
        && report.stop_readback_verified
        && report.stop_replace_verified
        && report.restart_reconciliation_verified
        && report.close_verified
        && report.stop_cancel_verified
        && report.zero_residual_orders
        && report.zero_residual_exposure;

    let bytes = serde_json::to_vec_pretty(&report)?;
    if let Some(p) = out_artifact {
        std::fs::write(p, &bytes)?;
    }
    let summary = if report.scenario_passed {
        format!(
            "Testnet functional proof PASSED on {} (fill+stop+replace+restart+close+zero residual)",
            params.symbol
        )
    } else {
        format!(
            "Testnet functional proof FAILED/PARTIAL on {}: {:?}",
            params.symbol, report.failure_reason
        )
    };
    if scenario_res.is_ok() {
        trust_store.record_checked(
            TrustedEvidenceKind::TestnetExecutionProof,
            &bytes,
            "n/a",
            &params.trust_fingerprint,
            report.scenario_passed,
            &summary,
            Utc::now().timestamp_millis(),
        )?;
    } else {
        let _ = trust_store.record_checked(
            TrustedEvidenceKind::TestnetExecutionProof,
            &bytes,
            "n/a",
            &params.trust_fingerprint,
            false,
            &summary,
            Utc::now().timestamp_millis(),
        );
    }
    scenario_res?;
    Ok(report)
}

/// Thin forwarding wrapper so `Engine::new_with_venues` can share `Arc<dyn VenueAdapter>`.
struct VenueBox(Arc<dyn VenueAdapter>);

#[async_trait::async_trait]
impl VenueAdapter for VenueBox {
    fn kind(&self) -> crate::core::VenueKind {
        self.0.kind()
    }
    fn is_production_venue(&self) -> bool {
        self.0.is_production_venue()
    }
    fn attach_pilot_authority(&self, cell: crate::live_gate::PilotAuthorityCell) {
        self.0.attach_pilot_authority(cell);
    }
    fn account_identity(&self) -> Option<(String, String)> {
        self.0.account_identity()
    }
    async fn fetch_account_fills(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<crate::ledger::ExchangeFill>> {
        self.0.fetch_account_fills(start_ms, end_ms).await
    }
    async fn fetch_account_funding(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<crate::ledger::FundingPayment>> {
        self.0.fetch_account_funding(start_ms, end_ms).await
    }
    async fn fetch_account_cash_flows(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<crate::settlement::ExternalCashFlow>> {
        self.0.fetch_account_cash_flows(start_ms, end_ms).await
    }
    async fn ping(&self) -> Result<()> {
        self.0.ping().await
    }
    async fn snapshot(&self, symbol: &str, lookback: usize) -> Result<crate::core::MarketSnapshot> {
        self.0.snapshot(symbol, lookback).await
    }
    async fn open_positions(&self) -> Result<Vec<crate::adapters::VenuePosition>> {
        self.0.open_positions().await
    }
    async fn submit_order(&self, intent: &OrderIntent) -> Result<crate::core::OrderResult> {
        self.0.submit_order(intent).await
    }
    async fn close_position(
        &self,
        symbol: &str,
        size: f64,
        side_is_buy_to_close: bool,
    ) -> Result<crate::core::OrderResult> {
        self.0
            .close_position(symbol, size, side_is_buy_to_close)
            .await
    }
    async fn account_equity_usd(&self) -> Result<f64> {
        self.0.account_equity_usd().await
    }
    async fn account_exposure_evidence(
        &self,
    ) -> Result<crate::adapters::account_evidence::AccountExposureEvidence> {
        self.0.account_exposure_evidence().await
    }
    async fn order_status_observation(
        &self,
        intent: &OrderIntent,
    ) -> Result<crate::order_status::Observation> {
        self.0.order_status_observation(intent).await
    }
    async fn open_exchange_orders(
        &self,
    ) -> Result<Vec<crate::execution_recovery::ExchangeOrderSnapshot>> {
        self.0.open_exchange_orders().await
    }
    async fn list_protective_stops(&self) -> Result<Vec<ProtectiveOrderSpec>> {
        self.0.list_protective_stops().await
    }
    async fn normalize_protective_trigger(
        &self,
        symbol: &str,
        trigger: rust_decimal::Decimal,
        side: Side,
    ) -> Result<rust_decimal::Decimal> {
        self.0
            .normalize_protective_trigger(symbol, trigger, side)
            .await
    }
    async fn place_protective_stop(
        &self,
        spec: &ProtectiveOrderSpec,
    ) -> Result<ProtectiveOrderSpec> {
        self.0.place_protective_stop(spec).await
    }
    async fn cancel_protective_stop(
        &self,
        symbol: &str,
        exchange_oid: Option<u64>,
        cloid: &str,
    ) -> Result<()> {
        self.0
            .cancel_protective_stop(symbol, exchange_oid, cloid)
            .await
    }
    async fn instrument_constraints(
        &self,
    ) -> Result<BTreeMap<String, crate::execution_recovery::InstrumentOrderConstraints>> {
        self.0.instrument_constraints().await
    }
}
