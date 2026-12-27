//! Downloads the raw files that a region is made from, with the `curl` that
//! Windows, macOS and most Linux systems come with.

use crate::config::{RegionSource, read_toml};
use crate::{Result, in_file};
use std::path::Path;
use std::process::Command;

const OSM: &str = "https://download.openstreetmap.fr/extracts/asia/indonesia";
const DEM: &str = "https://copernicus-dem-30m.s3.amazonaws.com";

/// Where a file comes from, by its name.
fn address(name: &str) -> Option<String> {
    if name.ends_with(".osm.pbf") {
        return Some(format!("{OSM}/{name}"));
    }
    let tile = name.strip_suffix(".tif")?;
    tile.starts_with("Copernicus_DSM_COG_10_")
        .then(|| format!("{DEM}/{tile}/{name}"))
}

/// Files that are there already stay as they are.
pub fn fetch(source_dir: &Path) -> Result<()> {
    let source: RegionSource = read_toml(&source_dir.join("region.toml"))?;
    let files: Vec<_> = source.osm.iter().chain(&source.dem).collect();
    for (i, file) in files.iter().enumerate() {
        let to = source_dir.join(file);
        let name = to.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let nth = format!("[{}/{}] {name}", i + 1, files.len());
        if to.exists() {
            println!("{nth}: sudah ada");
            continue;
        }
        let from = address(name).ok_or(format!(
            "{name} tidak bisa diunduh otomatis. Lihat README untuk sumbernya."
        ))?;
        println!("{nth}: mengunduh dari {from}");
        if let Some(folder) = to.parent() {
            in_file(std::fs::create_dir_all(folder), folder)?;
        }
        // A broken download must not look like a finished one.
        let part = to.with_extension("part");
        let status = Command::new("curl")
            .args(["--fail", "--location", "--retry", "3", "--progress-bar"])
            .arg("--output")
            .arg(&part)
            .arg(&from)
            .status()
            .map_err(|e| format!("curl tidak bisa dijalankan: {e}"))?;
        if !status.success() {
            return Err(format!("{from}: unduhan gagal ({status})"));
        }
        in_file(std::fs::rename(&part, &to), &to)?;
    }
    println!("Semua bahan {} ada.", source.name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn files_are_found_by_their_name() {
        assert_eq!(
            address("west_java.osm.pbf").unwrap(),
            "https://download.openstreetmap.fr/extracts/asia/indonesia/west_java.osm.pbf"
        );
        assert_eq!(
            address("Copernicus_DSM_COG_10_S07_00_E106_00_DEM.tif").unwrap(),
            "https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_S07_00_E106_00_DEM/Copernicus_DSM_COG_10_S07_00_E106_00_DEM.tif"
        );
        assert_eq!(address("sitinjau-lauik.osm.gz"), None);
    }
}
