//! LOT-03 — préflight vu de l'extérieur de la crate : une sonde injectée par
//! un appelant (futur `install_pipeline`, LOT-09) suffit à simuler un Mac
//! non conforme, et le garde-fou `gate` n'engage jamais l'étape suivante.

use std::path::Path;

use locamail_lib::error::AppError;
use locamail_lib::ipc::types::PreflightIssueCode;
use locamail_lib::preflight::{evaluate, gate, SystemProbe};

struct Mac8Go;

impl SystemProbe for Mac8Go {
    fn arch(&self) -> String {
        "aarch64".into()
    }
    fn macos_version(&self) -> Option<String> {
        Some("15.2".into())
    }
    fn memory_bytes(&self) -> Option<u64> {
        Some(8 * 1024 * 1024 * 1024)
    }
    fn free_disk_bytes(&self, _: &Path) -> Option<u64> {
        Some(200_000_000_000)
    }
    fn filevault_enabled(&self) -> Option<bool> {
        Some(true)
    }
}

#[test]
fn mac_8_go_bloque_le_pipeline_sans_telechargement() {
    let report = evaluate(&Mac8Go, Path::new("/"));
    assert_eq!(report.blocking.len(), 1);
    assert_eq!(report.blocking[0].code, PreflightIssueCode::Ram);
    assert_eq!(report.blocking[0].required, "16 Go");

    let mut downloaded = false;
    let res = gate(&report, || downloaded = true);
    assert!(matches!(res, Err(AppError::Preflight(_))));
    assert!(!downloaded);

    // Le rapport sérialisé est celui attendu par le front (bindings.ts).
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["ram_ok"], false);
    assert_eq!(json["ram_gb"], 8);
}
