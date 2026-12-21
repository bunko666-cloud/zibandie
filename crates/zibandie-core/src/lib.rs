pub mod boundary;
pub mod cbam;
pub mod error;
pub mod fixed;
pub mod inventory;
pub mod model;
pub mod pcf;
pub mod quality;

pub const VERSION: &str = "zibandie 0.1.0";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixed::Fixed;
    use crate::model::*;

    #[test]
    fn test_gwp100_ar6_exact() {
        assert_eq!(
            inventory::gwp100("CH4_fossil", Fixed::from_int(10)).unwrap(),
            Fixed::from_int(298)
        );
        assert_eq!(
            inventory::gwp100("CH4_biogenic", Fixed::from_int(10)).unwrap(),
            Fixed::from_int(270)
        );
        assert_eq!(
            inventory::gwp100("N2O", Fixed::from_int(2)).unwrap(),
            Fixed::from_int(546)
        );
        assert_eq!(
            inventory::gwp100("SF6", Fixed::parse_str("0.5").unwrap()).unwrap(),
            Fixed::from_int(12150)
        );
        assert_eq!(
            inventory::gwp100("R410A", Fixed::from_int(1)).unwrap(),
            Fixed::from_int(2256)
        );
        assert_eq!(
            inventory::gwp100("NF3", Fixed::from_int(1)).unwrap(),
            Fixed::from_int(17400)
        );
        assert!(inventory::gwp100("UNKNOWN_GAS", Fixed::ONE).is_err());
        assert!(inventory::gwp100("CO2", Fixed::from_int(-1)).is_err());
    }

    #[test]
    fn test_scope1_scope2_scope3_and_org_inventory() {
        let s1 = vec![
            Scope1Activity {
                source_id: "BOILER-1".into(),
                category: "stationary".into(),
                gas: "CO2".into(),
                activity_qty: Fixed::from_int(10000),
                emission_factor: Fixed::parse_str("1.879").unwrap(),
                unit: Some("m3".into()),
            },
            Scope1Activity {
                source_id: "CHILLER-1".into(),
                category: "fugitive".into(),
                gas: "HFC134a".into(),
                activity_qty: Fixed::from_int(5),
                emission_factor: Fixed::ONE,
                unit: Some("kg".into()),
            },
        ];
        let s2 = Scope2Input {
            kwh: Fixed::from_int(100_000),
            grid_ef_kg_per_kwh: Fixed::parse_str("0.494").unwrap(),
            residual_mix_ef_kg_per_kwh: Some(Fixed::parse_str("0.520").unwrap()),
            green_certificates_kwh: Fixed::from_int(80_000),
            ppa_kwh: Fixed::from_int(40_000),
            ppa_ef_kg_per_kwh: Fixed::ZERO,
        };
        let s2_res = inventory::scope2_dual(&s2).unwrap();
        assert_eq!(s2_res.effective_green_kwh, Fixed::from_int(100_000));
        assert_eq!(s2_res.capped_excess_kwh, Fixed::from_int(20_000));
        assert_eq!(s2_res.market_based_kg_co2e, Fixed::ZERO);
        assert_eq!(s2_res.re_ratio_pct, Fixed::HUNDRED);

        let s3 = vec![
            Scope3Item {
                item_id: "ALU-IMPORT".into(),
                category: "Cat1_Purchased_Goods".into(),
                activity_qty: Fixed::from_int(100),
                emission_factor: Fixed::from_int(1500),
                distance_km: None,
                unit: Some("tonne".into()),
            },
            Scope3Item {
                item_id: "OCEAN-FREIGHT".into(),
                category: "Cat4_Upstream_Transport".into(),
                activity_qty: Fixed::from_int(100),
                emission_factor: Fixed::parse_str("0.015").unwrap(),
                distance_km: Some(Fixed::from_int(10_000)),
                unit: Some("t-km".into()),
            },
        ];
        let inv = inventory::org_inventory(&OrgInventoryInput {
            organization: "Formosa EV".into(),
            reporting_year: 2026,
            scope1_activities: s1,
            scope2_electricity: s2,
            scope3_items: s3,
            revenue_million: Some(Fixed::from_int(100)),
            production_units: Some(Fixed::from_int(1000)),
        })
        .unwrap();
        assert!(inv.reconciliation.balanced);
        assert_eq!(inv.reconciliation.residual_kg_co2e, Fixed::ZERO);
        assert_eq!(inv.scope3.top_category.as_deref(), Some("Cat1_Purchased_Goods"));
    }

    #[test]
    fn test_bom_pcf_yield_cycle_hotspots_and_allocation() {
        let bom = vec![
            BomEdge {
                parent: "EV-PACK".into(),
                child: "MOD-CELL".into(),
                qty: Fixed::from_int(4),
                scrap_rate: Fixed::ZERO,
            },
            BomEdge {
                parent: "MOD-CELL".into(),
                child: "CELL-LFP".into(),
                qty: Fixed::from_int(12),
                scrap_rate: Fixed::parse_str("0.04").unwrap(),
            },
        ];
        let factors = vec![
            NodeCarbonFactor {
                item: "CELL-LFP".into(),
                material_ef: Fixed::from_int(10),
                process_kwh: Fixed::ZERO,
                grid_ef: None,
                process_co2e: Fixed::ZERO,
            },
            NodeCarbonFactor {
                item: "EV-PACK".into(),
                material_ef: Fixed::from_int(20),
                process_kwh: Fixed::from_int(10),
                grid_ef: Some(Fixed::parse_str("0.5").unwrap()),
                process_co2e: Fixed::from_int(5),
            },
        ];
        let res = pcf::bom_pcf(&bom, &factors).unwrap();
        assert_eq!(res.items["EV-PACK"].unit_pcf_kg_co2e, Fixed::from_int(530));
        assert_eq!(res.max_depth, 2);

        let hs = pcf::pcf_hotspots(&res, 2).unwrap();
        assert_eq!(hs.hotspots[0].item, "CELL-LFP");
        assert_eq!(hs.hotspots[0].kg_co2e, Fixed::from_int(500));

        let cyclic = vec![
            BomEdge { parent: "A".into(), child: "B".into(), qty: Fixed::ONE, scrap_rate: Fixed::ZERO },
            BomEdge { parent: "B".into(), child: "A".into(), qty: Fixed::ONE, scrap_rate: Fixed::ZERO },
        ];
        assert!(pcf::bom_pcf(&cyclic, &[]).is_err());

        let alloc = pcf::pcf_allocate(
            Fixed::from_int(100),
            &[
                CoProductOutput { product: "P1".into(), mass_kg: Fixed::ONE, economic_value: Fixed::from_int(10) },
                CoProductOutput { product: "P2".into(), mass_kg: Fixed::ONE, economic_value: Fixed::from_int(20) },
                CoProductOutput { product: "P3".into(), mass_kg: Fixed::ONE, economic_value: Fixed::from_int(30) },
            ],
            "mass",
        )
        .unwrap();
        assert_eq!(alloc.allocated_sum, Fixed::from_int(100));
        assert_eq!(alloc.residual, Fixed::ZERO);

        let alloc_econ = pcf::pcf_allocate(
            Fixed::from_int(600),
            &[
                CoProductOutput { product: "P1".into(), mass_kg: Fixed::ONE, economic_value: Fixed::from_int(10) },
                CoProductOutput { product: "P2".into(), mass_kg: Fixed::ONE, economic_value: Fixed::from_int(20) },
                CoProductOutput { product: "P3".into(), mass_kg: Fixed::ONE, economic_value: Fixed::from_int(30) },
            ],
            "economic",
        )
        .unwrap();
        assert_eq!(alloc_econ.allocations[2].allocated_co2e, Fixed::from_int(300));
        assert_eq!(alloc_econ.residual, Fixed::ZERO);
        assert!(pcf::pcf_allocate(Fixed::from_int(100), &[], "mass").is_err());
        assert!(pcf::pcf_allocate(Fixed::from_int(100), &[
            CoProductOutput { product: "P1".into(), mass_kg: Fixed::ONE, economic_value: Fixed::ONE }
        ], "invalid").is_err());
    }

    #[test]
    fn test_cbam_and_tw_carbon_fee() {
        let tw = cbam::tw_carbon_fee(
            Fixed::from_int(100_000),
            "plan_b",
            Fixed::ONE,
            Fixed::from_int(25_000),
        )
        .unwrap();
        assert_eq!(tw.chargeable_tco2e, Fixed::from_int(75_000));
        assert_eq!(tw.fee_twd, Fixed::from_int(7_500_000));

        let tw_k = cbam::tw_carbon_fee(
            Fixed::from_int(100_000),
            "plan_a",
            Fixed::parse_str("0.2").unwrap(),
            Fixed::ZERO,
        )
        .unwrap();
        assert_eq!(tw_k.chargeable_tco2e, Fixed::from_int(20_000));
        assert_eq!(tw_k.fee_twd, Fixed::from_int(1_000_000));

        let cb = cbam::cbam_calc(&CbamInput {
            product: "ALU-HOUSING".into(),
            export_tonnes: Fixed::from_int(1000),
            direct_embedded_tco2e_per_t: Fixed::parse_str("2.0").unwrap(),
            indirect_embedded_tco2e_per_t: Fixed::parse_str("0.5").unwrap(),
            eu_benchmark_tco2e_per_t: Fixed::parse_str("1.5").unwrap(),
            cbam_phase_in_pct: Fixed::parse_str("0.025").unwrap(),
            eu_ets_price_eur: Fixed::from_int(75),
            origin_carbon_price_twd: Fixed::from_int(100),
            fx_twd_per_eur: Fixed::from_int(35),
            include_indirect: true,
        })
        .unwrap();
        assert_eq!(cb.cbam_certificates_required, Fixed::parse_str("1037.5").unwrap());
        assert!(cb.origin_credit_eur > Fixed::ZERO);
        assert!(cb.net_cbam_payable_eur < cb.gross_eu_liability_eur);
    }

    #[test]
    fn test_group_boundary_and_lmdi_zero_residual() {
        let entities = vec![
            GroupEntity {
                entity_id: "HQ-TW".into(),
                ownership_pct: Fixed::ONE,
                has_operational_control: true,
                scope1_tco2e: Fixed::from_int(1000),
                scope2_tco2e: Fixed::from_int(500),
                scope3_tco2e: Fixed::from_int(2000),
            },
            GroupEntity {
                entity_id: "JV-JP".into(),
                ownership_pct: Fixed::parse_str("0.4").unwrap(),
                has_operational_control: false,
                scope1_tco2e: Fixed::from_int(500),
                scope2_tco2e: Fixed::from_int(500),
                scope3_tco2e: Fixed::ZERO,
            },
        ];
        let op = boundary::group_boundary(&entities, "operational_control").unwrap();
        assert_eq!(op.total_consolidated_tco2e, Fixed::from_int(3500));
        let eq = boundary::group_boundary(&entities, "equity_share").unwrap();
        assert_eq!(eq.total_consolidated_tco2e, Fixed::from_int(3900));

        let lmdi = boundary::lmdi_bridge(
            &[
                LmdiSegment { segment: "EV".into(), activity: Fixed::from_int(100), emissions_tco2e: Fixed::from_int(500) },
                LmdiSegment { segment: "ICE".into(), activity: Fixed::from_int(100), emissions_tco2e: Fixed::from_int(900) },
            ],
            &[
                LmdiSegment { segment: "EV".into(), activity: Fixed::from_int(160), emissions_tco2e: Fixed::from_int(640) },
                LmdiSegment { segment: "ICE".into(), activity: Fixed::from_int(80), emissions_tco2e: Fixed::from_int(680) },
            ],
        )
        .unwrap();
        assert_eq!(lmdi.delta_total_tco2e, Fixed::from_int(-80));
        assert_eq!(lmdi.residual_tco2e, Fixed::ZERO);
    }

    #[test]
    fn test_dqr_and_uncertainty() {
        let dqr = quality::dqr_score(&[
            DqrRecord { source_id: "S1".into(), emissions_tco2e: Fixed::from_int(800), pcaf_score: Fixed::from_int(1) },
            DqrRecord { source_id: "S2".into(), emissions_tco2e: Fixed::from_int(200), pcaf_score: Fixed::from_int(3) },
        ])
        .unwrap();
        assert_eq!(dqr.weighted_dqr_score, Fixed::parse_str("1.4").unwrap());
        assert_eq!(dqr.audit_grade, "A_Assurance_Ready");

        let unc = quality::uncertainty_95(&[
            UncertaintySource {
                source_id: "BOILER".into(),
                emissions_kg_co2e: Fixed::from_int(1000),
                ad_uncertainty_pct: Fixed::from_int(3),
                ef_uncertainty_pct: Fixed::from_int(4),
            },
        ])
        .unwrap();
        assert_eq!(unc.total_rel_uncertainty_pct, Fixed::from_int(5));
        assert_eq!(unc.lower_kg_co2e, Fixed::from_int(950));
        assert_eq!(unc.upper_kg_co2e, Fixed::from_int(1050));
    }

    #[test]
    fn test_fixed_decimal_zero_drift() {
        let a = Fixed::parse_str("0.1").unwrap();
        let b = Fixed::parse_str("0.2").unwrap();
        let c = Fixed::parse_str("0.3").unwrap();
        assert_eq!(a + b, c);
        assert_eq!((a + b).to_decimal_string(), "0.3");
    }
}
