use pgrx::prelude::*;
use pgrx::{AnyNumeric, JsonB};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::str::FromStr;
use zibandie_core::{
    boundary::{group_boundary, lmdi_bridge},
    cbam::{cbam_calc, tw_carbon_fee},
    error::ZbdError,
    fixed::Fixed,
    inventory::{gwp100, org_inventory, scope1_calc, scope2_dual, scope3_rollup},
    model::{
        BomEdge, BomPcfResult, CbamInput, CoProductOutput, DqrRecord, GroupEntity, LmdiSegment,
        NodeCarbonFactor, OrgInventoryInput, Scope1Activity, Scope2Input, Scope3Item,
        UncertaintySource,
    },
    pcf::{bom_pcf, pcf_allocate, pcf_hotspots},
    quality::{dqr_score, uncertainty_95},
    VERSION,
};

::pgrx::pg_module_magic!();

#[inline]
fn invalid_param(fn_name: &str, msg: impl std::fmt::Display) -> ! {
    ereport!(
        PgLogLevel::ERROR,
        PgSqlErrorCode::ERRCODE_INVALID_PARAMETER_VALUE,
        format!("{}: {}", fn_name, msg)
    );
    unreachable!()
}

fn parse_json<T: DeserializeOwned>(fn_name: &str, label: &str, val: JsonB) -> T {
    serde_json::from_value(val.0)
        .unwrap_or_else(|e| invalid_param(fn_name, format!("invalid {} JSON: {}", label, e)))
}

fn to_jsonb<T: Serialize>(fn_name: &str, res: Result<T, ZbdError>) -> JsonB {
    let ok = res.unwrap_or_else(|e| invalid_param(fn_name, e));
    JsonB(
        serde_json::to_value(ok)
            .unwrap_or_else(|e| invalid_param(fn_name, format!("serialization error: {}", e))),
    )
}

fn numeric_to_fixed(fn_name: &str, label: &str, n: AnyNumeric) -> Fixed {
    let s = n.to_string();
    Fixed::parse_str(&s)
        .unwrap_or_else(|e| invalid_param(fn_name, format!("invalid {} numeric '{}': {}", label, s, e)))
}

fn fixed_to_numeric(fn_name: &str, f: Fixed) -> AnyNumeric {
    let s = f.to_decimal_string();
    AnyNumeric::from_str(&s)
        .unwrap_or_else(|e| invalid_param(fn_name, format!("numeric conversion error '{}': {}", s, e)))
}

// ── Module 1: Organization GHG Inventory (ISO 14064-1 / GHG Protocol) ──

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_gwp100(gas: &str, mass_kg: AnyNumeric) -> AnyNumeric {
    let m = numeric_to_fixed("zbd_gwp100", "mass_kg", mass_kg);
    let res = gwp100(gas, m).unwrap_or_else(|e| invalid_param("zbd_gwp100", e));
    fixed_to_numeric("zbd_gwp100", res)
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_scope1_calc(activities: JsonB) -> JsonB {
    let acts: Vec<Scope1Activity> = parse_json("zbd_scope1_calc", "activities", activities);
    to_jsonb("zbd_scope1_calc", scope1_calc(&acts))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_scope2_dual(electricity: JsonB) -> JsonB {
    let inp: Scope2Input = parse_json("zbd_scope2_dual", "electricity", electricity);
    to_jsonb("zbd_scope2_dual", scope2_dual(&inp))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_scope3_rollup(items: JsonB) -> JsonB {
    let list: Vec<Scope3Item> = parse_json("zbd_scope3_rollup", "items", items);
    to_jsonb("zbd_scope3_rollup", scope3_rollup(&list))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_org_inventory(payload: JsonB) -> JsonB {
    let inp: OrgInventoryInput = parse_json("zbd_org_inventory", "payload", payload);
    to_jsonb("zbd_org_inventory", org_inventory(&inp))
}

// ── Module 2: Multi-Level BOM Product Carbon Footprint (ISO 14067 PCF) ──

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_bom_pcf(bom: JsonB, factors: JsonB) -> JsonB {
    let edges: Vec<BomEdge> = parse_json("zbd_bom_pcf", "bom", bom);
    let facs: Vec<NodeCarbonFactor> = parse_json("zbd_bom_pcf", "factors", factors);
    to_jsonb("zbd_bom_pcf", bom_pcf(&edges, &facs))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_pcf_allocate(total_co2e: AnyNumeric, outputs: JsonB, method: &str) -> JsonB {
    let tot = numeric_to_fixed("zbd_pcf_allocate", "total_co2e", total_co2e);
    let outs: Vec<CoProductOutput> = parse_json("zbd_pcf_allocate", "outputs", outputs);
    to_jsonb("zbd_pcf_allocate", pcf_allocate(tot, &outs, method))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_pcf_hotspots(pcf_result: JsonB, top_n: i32) -> JsonB {
    if top_n <= 0 {
        invalid_param("zbd_pcf_hotspots", "top_n must be strictly positive");
    }
    let pcf: BomPcfResult = parse_json("zbd_pcf_hotspots", "pcf_result", pcf_result);
    to_jsonb("zbd_pcf_hotspots", pcf_hotspots(&pcf, top_n as usize))
}

// ── Module 3: EU CBAM + Taiwan Carbon Fee ──

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_cbam_calc(payload: JsonB) -> JsonB {
    let inp: CbamInput = parse_json("zbd_cbam_calc", "payload", payload);
    to_jsonb("zbd_cbam_calc", cbam_calc(&inp))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_tw_carbon_fee(
    emissions_tco2e: AnyNumeric,
    plan_tier: &str,
    k_factor: AnyNumeric,
    threshold_tco2e: AnyNumeric,
) -> JsonB {
    let em = numeric_to_fixed("zbd_tw_carbon_fee", "emissions_tco2e", emissions_tco2e);
    let k = numeric_to_fixed("zbd_tw_carbon_fee", "k_factor", k_factor);
    let thr = numeric_to_fixed("zbd_tw_carbon_fee", "threshold_tco2e", threshold_tco2e);
    to_jsonb("zbd_tw_carbon_fee", tw_carbon_fee(em, plan_tier, k, thr))
}

// ── Module 4: Group Carbon Boundary & LMDI 3-Factor Attribution ──

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_group_boundary(entities: JsonB, method: &str) -> JsonB {
    let ents: Vec<GroupEntity> = parse_json("zbd_group_boundary", "entities", entities);
    to_jsonb("zbd_group_boundary", group_boundary(&ents, method))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_lmdi_bridge(base_segments: JsonB, curr_segments: JsonB) -> JsonB {
    let base: Vec<LmdiSegment> = parse_json("zbd_lmdi_bridge", "base_segments", base_segments);
    let curr: Vec<LmdiSegment> = parse_json("zbd_lmdi_bridge", "curr_segments", curr_segments);
    to_jsonb("zbd_lmdi_bridge", lmdi_bridge(&base, &curr))
}

// ── Module 5: Data Quality Rating (DQR / PCAF) & IPCC Uncertainty ──

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_dqr_score(records: JsonB) -> JsonB {
    let recs: Vec<DqrRecord> = parse_json("zbd_dqr_score", "records", records);
    to_jsonb("zbd_dqr_score", dqr_score(&recs))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_uncertainty_95(sources: JsonB) -> JsonB {
    let srcs: Vec<UncertaintySource> = parse_json("zbd_uncertainty_95", "sources", sources);
    to_jsonb("zbd_uncertainty_95", uncertainty_95(&srcs))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn zbd_version() -> &'static str {
    VERSION
}
