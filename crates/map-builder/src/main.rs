use geo::ChunkId;
use map_builder::Result;
use map_builder::build::{build_into, read_chunk, read_manifest};
use map_builder::config::RoadDefaults;
use map_builder::sample;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
map-builder: turns OSM and elevation data into Lintas Nusa chunks

  map-builder sample [--out data]
      Write the sources (not chunks) of both synthetic sample regions, in the
      folders sample and sample_west.
  map-builder build [--roads FILE]
      Build both sample regions into data/build.
  map-builder build [--source data/sample] [--out data/build/sample] [--roads FILE]
      With --source or --out: build all chunks of that one region. --roads
      replaces the built-in road defaults.
  map-builder fetch --source data/bakauheni
      Download the raw files of a region that are missing, with curl.
  map-builder pack --map data/build/java --out FOLDER [--volume MEGABYTES]
      Copy a built map for players: all chunks in a few files of at most that
      many megabytes (512).
  map-builder export-glb [--map data/build/sample] --out FILE [--chunk X,Y [--radius N]]
      Export chunks as GLB. Without --chunk, the whole region.
";

struct Args(Vec<(String, String)>);

impl Args {
    fn parse(args: &[String], allowed: &[&str]) -> Result<Self> {
        let mut out = Vec::new();
        let mut it = args.iter();
        while let Some(key) = it.next() {
            if !allowed.contains(&key.as_str()) {
                return Err(format!("unknown option '{key}'\n\n{USAGE}"));
            }
            let value = it.next().ok_or(format!("{key} needs a value"))?;
            out.push((key.clone(), value.clone()));
        }
        Ok(Self(out))
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn path(&self, key: &str, default: &str) -> PathBuf {
        PathBuf::from(self.get(key).unwrap_or(default))
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (command, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => ("help", &[][..]),
    };
    match command {
        "sample" => {
            let out = Args::parse(rest, &["--out"])?.path("--out", "data");
            sample::write_samples(&out)?;
            println!("Data buatan ditulis ke {}", out.display());
        }
        "build" => {
            let args = Args::parse(rest, &["--source", "--out", "--roads"])?;
            map_builder::clock::start();
            let defaults = RoadDefaults::load(args.get("--roads").map(Path::new))?;
            let jobs = if args.get("--source").or(args.get("--out")).is_some() {
                let source = args.path("--source", "data/sample");
                vec![(source, args.path("--out", "data/build/sample"))]
            } else {
                [sample::EAST, sample::WEST]
                    .map(|name| {
                        (
                            Path::new("data").join(name),
                            Path::new("data/build").join(name),
                        )
                    })
                    .to_vec()
            };
            build(&jobs, &defaults)?;
        }
        "fetch" => {
            let args = Args::parse(rest, &["--source"])?;
            let source = args.get("--source").ok_or("fetch needs --source FOLDER")?;
            map_builder::fetch::fetch(Path::new(source))?;
        }
        "pack" => pack(&Args::parse(rest, &["--map", "--out", "--volume"])?)?,
        "export-glb" => export_glb(&Args::parse(
            rest,
            &["--map", "--out", "--chunk", "--radius"],
        )?)?,
        "help" | "--help" | "-h" => print!("{USAGE}"),
        other => return Err(format!("unknown command '{other}'\n\n{USAGE}")),
    }
    Ok(())
}

/// Builds every source folder into its output folder, all at the same time.
fn build(jobs: &[(PathBuf, PathBuf)], defaults: &RoadDefaults) -> Result<()> {
    let results: Vec<Result<_>> = std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .iter()
            .map(|(source, out)| {
                scope.spawn(move || {
                    let built = build_into(source, defaults, out)?;
                    Ok((built.report, built.manifest.chunks.len()))
                })
            })
            .collect();
        let finished = handles.into_iter();
        finished
            .map(|h| h.join().expect("a build panicked"))
            .collect()
    });
    for ((_, out), result) in jobs.iter().zip(results) {
        let (report, chunks) = result?;
        println!("{report}\n{chunks} chunk ditulis ke {}\n", out.display());
    }
    Ok(())
}

fn pack(args: &Args) -> Result<()> {
    let map = PathBuf::from(args.get("--map").ok_or("pack needs --map FOLDER")?);
    let out = PathBuf::from(args.get("--out").ok_or("pack needs --out FOLDER")?);
    let megabytes: u32 = args
        .get("--volume")
        .unwrap_or("512")
        .parse()
        .ok()
        .filter(|m| (1..=2000).contains(m))
        .ok_or("--volume must be from 1 to 2000")?;
    let volumes = map_builder::build::pack(&map, &out, megabytes << 20)?;
    println!("Peta dikemas ke {} dalam {volumes} berkas", out.display());
    Ok(())
}

fn export_glb(args: &Args) -> Result<()> {
    let map = args.path("--map", "data/build/sample");
    let out = PathBuf::from(args.get("--out").ok_or("export-glb needs --out FILE")?);
    let manifest = read_manifest(&map)?;
    let radius: i32 = args
        .get("--radius")
        .unwrap_or("0")
        .parse()
        .map_err(|_| "--radius must be a whole number")?;
    let center = match args.get("--chunk") {
        Some(text) => {
            let parts: Vec<i32> = text
                .split(',')
                .filter_map(|v| v.trim().parse().ok())
                .collect();
            let [x, y] = parts[..] else {
                return Err("--chunk must look like 12,-7".into());
            };
            Some([x, y])
        }
        None => None,
    };
    let chunks = manifest
        .chunks
        .iter()
        .filter(|c| {
            center.is_none_or(|m| (c[0] - m[0]).abs() <= radius && (c[1] - m[1]).abs() <= radius)
        })
        .map(|c| read_chunk(&map, ChunkId::new(manifest.island, c[0], c[1])))
        .collect::<Result<Vec<_>>>()?;
    let bytes = map_builder::glb::export(&chunks)?;
    std::fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("{} chunk diekspor ke {}", chunks.len(), out.display());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("Error: {message}");
            ExitCode::FAILURE
        }
    }
}

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;
