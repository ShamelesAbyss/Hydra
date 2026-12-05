//! Venue adapter trait + registry.
//!
//! v1.4.3: Ethereum/Uniswap path removed. Hyperliquid covers every perp the
//! user actually trades (180+ assets including ETH, BTC, HYPE, SOL), with
//! sub-second fills, no gas, and no MEV exposure. Single-venue keeps the
//! codebase lean.

use anyhow::Result;
use async_trait::async_trait;

use crate::config::AppConfig;
use crate::core::{MarketSnapshot, OrderIntent, OrderResult, VenueKind};

pub mod account_evidence;
pub mod hyperliquid;
pub mod position_evidence;

#[derive(Clone, Debug)]
pub struct OrderReceipt {
    pub result: OrderResult,
    pub precise_fill: Option<crate::execution_facts::PreciseFill>,
}

#[async_trait]
pub trait VenueAdapter: Send + Sync {
    fn kind(&self) -> VenueKind;

    /// Returns `true` if this adapter targets a non-loopback real exchange endpoint.
    fn is_production_venue(&self) -> bool {
        false
    }

    /// Attach the shared restricted-pilot authority consulted at the final signing boundary.
    fn attach_pilot_authority(&self, _cell: crate::live_gate::PilotAuthorityCell) {}

    /// `(account_address, signer_address)` the adapter is bound to, when authenticated.
    fn account_identity(&self) -> Option<(String, String)> {
        None
    }

    /// Private account WebSocket endpoint when this transport supplies a live/testnet stream.
    fn account_stream_ws_url(&self) -> Option<String> {
        None
    }

    /// Authoritative exchange fills (venue/account scoped) in `[start_ms, end_ms]`.
    async fn fetch_account_fills(
        &self,
        _start_ms: i64,
        _end_ms: i64,
    ) -> Result<Vec<crate::ledger::ExchangeFill>> {
        anyhow::bail!("venue does not supply authoritative account fills")
    }

    /// Authoritative per-position funding payments in `[start_ms, end_ms]`.
    async fn fetch_account_funding(
        &self,
        _start_ms: i64,
        _end_ms: i64,
    ) -> Result<Vec<crate::ledger::FundingPayment>> {
        anyhow::bail!("venue does not supply authoritative account funding")
    }

    /// Authoritative non-funding deposits/withdrawals/transfers in `[start_ms, end_ms]`.
    async fn fetch_account_cash_flows(
        &self,
        _start_ms: i64,
        _end_ms: i64,
    ) -> Result<Vec<crate::settlement::ExternalCashFlow>> {
        anyhow::bail!("venue does not supply authoritative account cash flows")
    }

    /// Live/best-effort health ping.
    async fn ping(&self) -> Result<()>;

    /// Fetch a market snapshot (candles + mid + book-derived spread if possible).
    async fn snapshot(&self, symbol: &str, lookback: usize) -> Result<MarketSnapshot>;

    /// Pull the venue-reported open positions for the configured account.
    async fn open_positions(&self) -> Result<Vec<VenuePosition>>;

    /// Optional exact post-order proof. Legacy adapters retain unknown precision.
    async fn position_snapshot(&self) -> Result<Option<position_evidence::PositionSnapshot>> {
        Ok(None)
    }

    /// Submit an order. When live_trading is disabled upstream, this is never called.
    async fn submit_order(&self, intent: &OrderIntent) -> Result<OrderResult>;

    /// Legacy adapters may omit precision; native filled receipts preserve it.
    async fn submit_order_with_evidence(&self, intent: &OrderIntent) -> Result<OrderReceipt> {
        Ok(OrderReceipt {
            result: self.submit_order(intent).await?,
            precise_fill: None,
        })
    }

    /// Engine submission boundary. Native implementations record actual unsigned
    /// action provenance through this opaque capability before signing/write.
    /// Legacy/custom adapters retain their existing evidence path.
    async fn submit_order_journaled(
        &self,
        intent: &OrderIntent,
        _journal: &crate::submission_wire::SubmissionJournal<'_>,
    ) -> Result<OrderReceipt> {
        self.submit_order_with_evidence(intent).await
    }

    /// Close / reduce a position on the venue. Implementations may noop if N/A.
    async fn close_position(
        &self,
        symbol: &str,
        size: f64,
        side_is_buy_to_close: bool,
    ) -> Result<OrderResult>;

    /// USD-denominated equity for compounding/risk sizing.
    async fn account_equity_usd(&self) -> Result<f64>;

    /// Scoped, identity-preserving evidence for conservative reservation release.
    /// Unsupported adapters cannot authorize automatic reconciliation.
    async fn account_exposure_evidence(&self) -> Result<account_evidence::AccountExposureEvidence> {
        anyhow::bail!("venue does not supply scoped account exposure evidence")
    }

    /// Read-only lifecycle evidence; never resubmit or resolve an intent here.
    async fn order_status_observation(
        &self,
        _intent: &OrderIntent,
    ) -> Result<crate::order_status::Observation> {
        anyhow::bail!("venue does not supply scoped order status observations")
    }

    /// Fresh positions plus pending entry exposure. No fallback to local estimates.
    async fn risk_snapshot(&self) -> Result<crate::aegis::AccountSnapshot> {
        anyhow::bail!("venue does not supply an authoritative risk snapshot")
    }

    /// Authoritative open order list from the venue for startup & restart reconciliation.
    async fn open_exchange_orders(
        &self,
    ) -> Result<Vec<crate::execution_recovery::ExchangeOrderSnapshot>> {
        anyhow::bail!("venue does not supply authoritative open order snapshots")
    }

    /// List native reduce-only protective stop orders currently resting on the venue.
    async fn list_protective_stops(
        &self,
    ) -> Result<Vec<crate::protective_orders::ProtectiveOrderSpec>> {
        anyhow::bail!("venue does not supply native protective stop inspection")
    }

    /// Per-symbol exchange precision & leverage constraints derived from venue metadata.
    async fn instrument_constraints(
        &self,
    ) -> Result<
        std::collections::BTreeMap<String, crate::execution_recovery::InstrumentOrderConstraints>,
    > {
        Ok(std::collections::BTreeMap::new())
    }

    /// Return the trigger the venue will actually place for the requested stop.
    async fn normalize_protective_trigger(
        &self,
        _symbol: &str,
        trigger: rust_decimal::Decimal,
        _side: crate::core::Side,
    ) -> Result<rust_decimal::Decimal> {
        Ok(trigger)
    }

    /// Place a verified native `reduce_only: true` exchange protective stop order.
    async fn place_protective_stop(
        &self,
        _spec: &crate::protective_orders::ProtectiveOrderSpec,
    ) -> Result<crate::protective_orders::ProtectiveOrderSpec> {
        anyhow::bail!("venue does not support native protective stop placement")
    }

    /// Cancel an orphaned/superseded protective stop order on the venue.
    async fn cancel_protective_stop(
        &self,
        _symbol: &str,
        _exchange_oid: Option<u64>,
        _cloid: &str,
    ) -> Result<()> {
        anyhow::bail!("venue does not support native protective stop cancellation")
    }
}

#[derive(Debug, Clone)]
pub struct VenuePosition {
    pub symbol: String,
    pub size: f64, // signed: + long, - short
    pub entry_price: f64,
    pub unrealized_pnl: f64,
    pub leverage: f64,
}

pub async fn make_venue(kind: VenueKind, cfg: &AppConfig) -> Result<Box<dyn VenueAdapter>> {
    match kind {
        VenueKind::Hyperliquid => {
            let v = hyperliquid::HyperliquidAdapter::new(cfg).await?;
            Ok(Box::new(v))
        }
    }
}
