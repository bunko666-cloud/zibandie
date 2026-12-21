use crate::fixed::Fixed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ── Module 1: Organization GHG Inventory (ISO 14064-1 / GHG Protocol) ──

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Scope1Activity {
    pub source_id: String,
    pub category: String,
    #[serde(default = "default_co2")]
    pub gas: String,
    pub activity_qty: Fixed,
    pub emission_factor: Fixed,
    #[serde(default)]
    pub unit: Option<String>,
}

fn default_co2() -> String {
    "CO2".to_string()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Scope1SourceResult {
    pub source_id: String,
    pub category: String,
    pub gas: String,
    pub activity_qty: Fixed,
    pub emission_factor: Fixed,
    pub gas_mass_kg: Fixed,
    pub gwp100: Fixed,
    pub kg_co2e: Fixed,
    pub t_co2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Scope1Result {
    pub sources: Vec<Scope1SourceResult>,
    pub by_category: BTreeMap<String, Fixed>,
    pub by_gas: BTreeMap<String, Fixed>,
    pub total_kg_co2e: Fixed,
    pub total_t_co2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Scope2Input {
    pub kwh: Fixed,
    pub grid_ef_kg_per_kwh: Fixed,
    #[serde(default)]
    pub residual_mix_ef_kg_per_kwh: Option<Fixed>,
    #[serde(default, alias = "t_rec_kwh")]
    pub green_certificates_kwh: Fixed,
    #[serde(default)]
    pub ppa_kwh: Fixed,
    #[serde(default)]
    pub ppa_ef_kg_per_kwh: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Scope2DualResult {
    pub kwh: Fixed,
    pub location_based_kg_co2e: Fixed,
    pub location_based_t_co2e: Fixed,
    pub market_based_kg_co2e: Fixed,
    pub market_based_t_co2e: Fixed,
    pub effective_green_kwh: Fixed,
    pub capped_excess_kwh: Fixed,
    pub uncovered_kwh: Fixed,
    pub re_ratio_pct: Fixed,
    pub market_reduction_kg_co2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Scope3Item {
    pub item_id: String,
    pub category: String,
    pub activity_qty: Fixed,
    pub emission_factor: Fixed,
    #[serde(default)]
    pub distance_km: Option<Fixed>,
    #[serde(default)]
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Scope3ItemResult {
    pub item_id: String,
    pub category: String,
    pub kg_co2e: Fixed,
    pub t_co2e: Fixed,
    pub share_pct: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Scope3CategorySummary {
    pub category: String,
    pub kg_co2e: Fixed,
    pub t_co2e: Fixed,
    pub share_pct: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Scope3Result {
    pub items: Vec<Scope3ItemResult>,
    pub by_category: Vec<Scope3CategorySummary>,
    pub total_kg_co2e: Fixed,
    pub total_t_co2e: Fixed,
    pub top_category: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OrgInventoryInput {
    pub organization: String,
    pub reporting_year: i32,
    #[serde(default)]
    pub scope1_activities: Vec<Scope1Activity>,
    pub scope2_electricity: Scope2Input,
    #[serde(default)]
    pub scope3_items: Vec<Scope3Item>,
    #[serde(default)]
    pub revenue_million: Option<Fixed>,
    #[serde(default)]
    pub production_units: Option<Fixed>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct InventoryReconciliation {
    pub balanced: bool,
    pub scope1_share_pct: Fixed,
    pub scope2_market_share_pct: Fixed,
    pub scope3_share_pct: Fixed,
    pub residual_kg_co2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OrgInventoryResult {
    pub organization: String,
    pub reporting_year: i32,
    pub scope1: Scope1Result,
    pub scope2: Scope2DualResult,
    pub scope3: Scope3Result,
    pub scope12_location_t_co2e: Fixed,
    pub scope12_market_t_co2e: Fixed,
    pub total_location_based_kg_co2e: Fixed,
    pub total_location_based_t_co2e: Fixed,
    pub total_market_based_kg_co2e: Fixed,
    pub total_market_based_t_co2e: Fixed,
    pub intensity_per_revenue_t_co2e: Option<Fixed>,
    pub intensity_per_unit_kg_co2e: Option<Fixed>,
    pub reconciliation: InventoryReconciliation,
}

// ── Module 2: Multi-Level BOM Product Carbon Footprint (ISO 14067 PCF) ──

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BomEdge {
    pub parent: String,
    pub child: String,
    #[serde(alias = "qty_per")]
    pub qty: Fixed,
    #[serde(default)]
    pub scrap_rate: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NodeCarbonFactor {
    pub item: String,
    #[serde(default)]
    pub material_ef: Fixed,
    #[serde(default)]
    pub process_kwh: Fixed,
    #[serde(default)]
    pub grid_ef: Option<Fixed>,
    #[serde(default)]
    pub process_co2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PcfContributor {
    pub item: String,
    pub source_type: String,
    pub kg_co2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NodePcfResult {
    pub item: String,
    pub depth: u32,
    pub direct_material_co2e: Fixed,
    pub direct_energy_co2e: Fixed,
    pub direct_process_co2e: Fixed,
    pub rolled_child_co2e: Fixed,
    pub unit_pcf_kg_co2e: Fixed,
    pub contributors: Vec<PcfContributor>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BomPcfResult {
    pub roots: Vec<String>,
    pub max_depth: u32,
    pub items: BTreeMap<String, NodePcfResult>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CoProductOutput {
    pub product: String,
    #[serde(default)]
    pub mass_kg: Fixed,
    #[serde(default)]
    pub economic_value: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AllocatedOutput {
    pub product: String,
    pub driver_value: Fixed,
    pub share_pct: Fixed,
    pub allocated_co2e: Fixed,
    pub unit_co2e_per_kg: Option<Fixed>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PcfAllocationResult {
    pub method: String,
    pub total_co2e: Fixed,
    pub allocations: Vec<AllocatedOutput>,
    pub allocated_sum: Fixed,
    pub residual: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HotspotEntry {
    pub rank: usize,
    pub item: String,
    pub source_type: String,
    pub kg_co2e: Fixed,
    pub share_pct: Fixed,
    pub cumulative_pct: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PcfHotspotsResult {
    pub root_item: String,
    pub total_pcf_kg_co2e: Fixed,
    pub top_n: usize,
    pub hotspots: Vec<HotspotEntry>,
    pub others_kg_co2e: Fixed,
    pub others_share_pct: Fixed,
}

// ── Module 3: EU CBAM + Taiwan Carbon Fee ──

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CbamInput {
    pub product: String,
    pub export_tonnes: Fixed,
    pub direct_embedded_tco2e_per_t: Fixed,
    #[serde(default)]
    pub indirect_embedded_tco2e_per_t: Fixed,
    #[serde(default)]
    pub eu_benchmark_tco2e_per_t: Fixed,
    pub cbam_phase_in_pct: Fixed,
    pub eu_ets_price_eur: Fixed,
    #[serde(default)]
    pub origin_carbon_price_twd: Fixed,
    pub fx_twd_per_eur: Fixed,
    #[serde(default = "default_true")]
    pub include_indirect: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CbamResult {
    pub product: String,
    pub export_tonnes: Fixed,
    pub specific_embedded_tco2e_per_t: Fixed,
    pub free_allocation_per_t: Fixed,
    pub chargeable_tco2e_per_t: Fixed,
    pub cbam_certificates_required: Fixed,
    pub gross_eu_liability_eur: Fixed,
    pub origin_credit_eur: Fixed,
    pub net_cbam_payable_eur: Fixed,
    pub net_cbam_payable_twd: Fixed,
    pub effective_carbon_cost_per_tonne_twd: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TwCarbonFeeResult {
    pub emissions_tco2e: Fixed,
    pub plan_tier: String,
    pub rate_twd_per_tco2e: Fixed,
    pub threshold_tco2e: Fixed,
    pub k_factor: Fixed,
    pub chargeable_tco2e: Fixed,
    pub fee_twd: Fixed,
    pub effective_rate_twd_per_tco2e: Fixed,
}

// ── Module 4: Group Carbon Boundary & LMDI 3-Factor Attribution ──

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GroupEntity {
    pub entity_id: String,
    pub ownership_pct: Fixed,
    pub has_operational_control: bool,
    pub scope1_tco2e: Fixed,
    pub scope2_tco2e: Fixed,
    #[serde(default)]
    pub scope3_tco2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ConsolidatedEntityResult {
    pub entity_id: String,
    pub inclusion_factor: Fixed,
    pub consolidated_scope1_tco2e: Fixed,
    pub consolidated_scope2_tco2e: Fixed,
    pub consolidated_scope3_tco2e: Fixed,
    pub consolidated_total_tco2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GroupBoundaryResult {
    pub method: String,
    pub entities: Vec<ConsolidatedEntityResult>,
    pub total_scope1_tco2e: Fixed,
    pub total_scope2_tco2e: Fixed,
    pub total_scope3_tco2e: Fixed,
    pub total_consolidated_tco2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LmdiSegment {
    pub segment: String,
    pub activity: Fixed,
    pub emissions_tco2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LmdiSegmentEffect {
    pub segment: String,
    pub base_emissions_tco2e: Fixed,
    pub curr_emissions_tco2e: Fixed,
    pub delta_tco2e: Fixed,
    pub activity_effect_tco2e: Fixed,
    pub structure_effect_tco2e: Fixed,
    pub intensity_effect_tco2e: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LmdiBridgeResult {
    pub base_total_tco2e: Fixed,
    pub curr_total_tco2e: Fixed,
    pub delta_total_tco2e: Fixed,
    pub activity_effect_tco2e: Fixed,
    pub structure_effect_tco2e: Fixed,
    pub intensity_effect_tco2e: Fixed,
    pub residual_tco2e: Fixed,
    pub segments: Vec<LmdiSegmentEffect>,
}

// ── Module 5: Data Quality Rating (DQR / PCAF) & IPCC Uncertainty ──

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DqrRecord {
    pub source_id: String,
    pub emissions_tco2e: Fixed,
    pub pcaf_score: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DqrResult {
    pub total_emissions_tco2e: Fixed,
    pub weighted_dqr_score: Fixed,
    pub primary_data_share_pct: Fixed,
    pub tier_share_pct: BTreeMap<String, Fixed>,
    pub audit_grade: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UncertaintySource {
    pub source_id: String,
    pub emissions_kg_co2e: Fixed,
    pub ad_uncertainty_pct: Fixed,
    pub ef_uncertainty_pct: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UncertaintySourceResult {
    pub source_id: String,
    pub emissions_kg_co2e: Fixed,
    pub combined_uncertainty_pct: Fixed,
    pub variance_contribution_pct: Fixed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UncertaintyResult {
    pub total_kg_co2e: Fixed,
    pub total_rel_uncertainty_pct: Fixed,
    pub half_width_kg_co2e: Fixed,
    pub lower_kg_co2e: Fixed,
    pub upper_kg_co2e: Fixed,
    pub sources: Vec<UncertaintySourceResult>,
}
