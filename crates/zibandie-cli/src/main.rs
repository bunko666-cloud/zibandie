use clap::{Parser, Subcommand};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::process::ExitCode;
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

#[derive(Parser)]
#[command(
    name = "zibandie",
    version = "0.1.0",
    about = "Taiwan Purple Crow Butterfly (zibandie) — Pure-Rust ISO 14064-1 GHG Inventory, ISO 14067 BOM PCF, EU CBAM & Taiwan Carbon Fee CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Version,
    Gwp100 {
        #[arg(long)]
        gas: String,
        #[arg(long)]
        mass_kg: String,
    },
    Scope1 {
        #[arg(long)]
        activities: String,
    },
    Scope2 {
        #[arg(long)]
        electricity: String,
    },
    Scope3 {
        #[arg(long)]
        items: String,
    },
    OrgInventory {
        #[arg(long)]
        payload: String,
    },
    BomPcf {
        #[arg(long)]
        bom: String,
        #[arg(long)]
        factors: String,
    },
    PcfAllocate {
        #[arg(long)]
        total_co2e: String,
        #[arg(long)]
        outputs: String,
        #[arg(long)]
        method: String,
    },
    PcfHotspots {
        #[arg(long)]
        pcf_result: String,
        #[arg(long)]
        top_n: usize,
    },
    Cbam {
        #[arg(long)]
        payload: String,
    },
    TwCarbonFee {
        #[arg(long)]
        emissions_tco2e: String,
        #[arg(long)]
        plan_tier: String,
        #[arg(long, default_value = "1")]
        k_factor: String,
        #[arg(long, default_value = "25000")]
        threshold_tco2e: String,
    },
    GroupBoundary {
        #[arg(long)]
        entities: String,
        #[arg(long)]
        method: String,
    },
    LmdiBridge {
        #[arg(long)]
        base_segments: String,
        #[arg(long)]
        curr_segments: String,
    },
    DqrScore {
        #[arg(long)]
        records: String,
    },
    Uncertainty95 {
        #[arg(long)]
        sources: String,
    },
}

fn parse_json<T: DeserializeOwned>(raw: &str) -> Result<T, ZbdError> {
    serde_json::from_str(raw).map_err(|e| ZbdError::new(format!("invalid JSON: {}", e)))
}

fn print_json<T: Serialize>(res: Result<T, ZbdError>) -> ExitCode {
    match res {
        Ok(val) => match serde_json::to_string(&val) {
            Ok(s) => {
                println!("{}", s);
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("serialization error: {}", e);
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Commands::Version => {
            println!("{}", VERSION);
            ExitCode::SUCCESS
        }
        Commands::Gwp100 { gas, mass_kg } => match Fixed::parse_str(&mass_kg).and_then(|m| gwp100(&gas, m)) {
            Ok(v) => {
                println!("{}", v.to_decimal_string());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {}", e);
                ExitCode::FAILURE
            }
        },
        Commands::Scope1 { activities } => {
            print_json(parse_json::<Vec<Scope1Activity>>(&activities).and_then(|a| scope1_calc(&a)))
        }
        Commands::Scope2 { electricity } => {
            print_json(parse_json::<Scope2Input>(&electricity).and_then(|e| scope2_dual(&e)))
        }
        Commands::Scope3 { items } => {
            print_json(parse_json::<Vec<Scope3Item>>(&items).and_then(|i| scope3_rollup(&i)))
        }
        Commands::OrgInventory { payload } => {
            print_json(parse_json::<OrgInventoryInput>(&payload).and_then(|p| org_inventory(&p)))
        }
        Commands::BomPcf { bom, factors } => print_json(
            parse_json::<Vec<BomEdge>>(&bom).and_then(|b| {
                parse_json::<Vec<NodeCarbonFactor>>(&factors).and_then(|f| bom_pcf(&b, &f))
            }),
        ),
        Commands::PcfAllocate {
            total_co2e,
            outputs,
            method,
        } => print_json(Fixed::parse_str(&total_co2e).and_then(|t| {
            parse_json::<Vec<CoProductOutput>>(&outputs).and_then(|o| pcf_allocate(t, &o, &method))
        })),
        Commands::PcfHotspots { pcf_result, top_n } => {
            print_json(parse_json::<BomPcfResult>(&pcf_result).and_then(|p| pcf_hotspots(&p, top_n)))
        }
        Commands::Cbam { payload } => {
            print_json(parse_json::<CbamInput>(&payload).and_then(|p| cbam_calc(&p)))
        }
        Commands::TwCarbonFee {
            emissions_tco2e,
            plan_tier,
            k_factor,
            threshold_tco2e,
        } => print_json(Fixed::parse_str(&emissions_tco2e).and_then(|e| {
            Fixed::parse_str(&k_factor).and_then(|k| {
                Fixed::parse_str(&threshold_tco2e)
                    .and_then(|thr| tw_carbon_fee(e, &plan_tier, k, thr))
            })
        })),
        Commands::GroupBoundary { entities, method } => print_json(
            parse_json::<Vec<GroupEntity>>(&entities).and_then(|e| group_boundary(&e, &method)),
        ),
        Commands::LmdiBridge {
            base_segments,
            curr_segments,
        } => print_json(parse_json::<Vec<LmdiSegment>>(&base_segments).and_then(|b| {
            parse_json::<Vec<LmdiSegment>>(&curr_segments).and_then(|c| lmdi_bridge(&b, &c))
        })),
        Commands::DqrScore { records } => {
            print_json(parse_json::<Vec<DqrRecord>>(&records).and_then(|r| dqr_score(&r)))
        }
        Commands::Uncertainty95 { sources } => print_json(
            parse_json::<Vec<UncertaintySource>>(&sources).and_then(|s| uncertainty_95(&s)),
        ),
    }
}
