//! `fruttyfly` - the fly's command line and console.
//!
//! Every command is a thin adapter over the library crates: the CLI owns no
//! simulation logic, it only formats and dispatches.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use fruttyfly_core::{circuits, Affordance, Organism};
use fruttyfly_hub::{HubClient, UreqTransport, DEFAULT_HUB};
use serde_json::json;

/// Digital fly organism for the GSV ecosystem.
#[derive(Debug, Parser)]
#[command(name = "fruttyfly", version, about)]
struct Cli {
    /// GSV hub base URL.
    #[arg(long, global = true, default_value = DEFAULT_HUB)]
    hub: String,
    /// Deterministic seed.
    #[arg(long, global = true, default_value_t = 7)]
    seed: u64,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the fly headless and print a digest.
    Run {
        /// Ticks to simulate.
        #[arg(long, default_value_t = 200)]
        ticks: u64,
        /// Print every tick instead of every 20th.
        #[arg(long)]
        verbose: bool,
        /// Train one episode first.
        #[arg(long)]
        train: bool,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Train episodes and print their reports.
    Train {
        /// Episodes to run.
        #[arg(long, default_value_t = 4)]
        episodes: u32,
        /// Ticks per episode.
        #[arg(long, default_value_t = 200)]
        ticks: u64,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Probe the GSV mesh through the hub.
    Mesh {
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
        /// Join the live mesh as `fruttyfly-sim` before the snapshot.
        #[arg(long)]
        join: bool,
        /// Poll for tasks this many times after joining (each poll refreshes the lease).
        #[arg(long, default_value_t = 0)]
        polls: u32,
        /// Worker rounds: poll and execute probe tasks as this peer (0 = off).
        #[arg(long, default_value_t = 0)]
        work: u32,
        /// Seconds between polls.
        #[arg(long, default_value_t = 15)]
        interval_secs: u64,
    },
    /// Ship the KC->MBON slab to the mesh and compare it with the local product.
    MeshCompute {
        /// Shards for the weights_matvec task.
        #[arg(long, default_value_t = 2)]
        shards: usize,
        /// Ticks of fly life before the slab and the KC code are taken.
        #[arg(long, default_value_t = 1000)]
        warmup_ticks: u64,
        /// Seconds to wait for the mesh group to finish.
        #[arg(long, default_value_t = 90)]
        wait_secs: u64,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Run the fly's propagate matrix across mesh peers and assemble locally.
    MeshForward {
        /// Requested shards per population (clamped to the rows' divisors).
        #[arg(long, default_value_t = 2)]
        shards: usize,
        /// Ticks of fly life before the spike vector and matrix are taken.
        #[arg(long, default_value_t = 1000)]
        warmup_ticks: u64,
        /// Seconds to wait for each population group.
        #[arg(long, default_value_t = 90)]
        wait_secs: u64,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Serve the web lab.
    Lab {
        /// Loopback port.
        #[arg(long, default_value_t = 9781)]
        port: u16,
        /// Bind all interfaces instead of loopback.
        #[arg(long)]
        allow_lan: bool,
        /// API token (auto-generated when --allow-lan is set without one).
        #[arg(long)]
        token: Option<String>,
    },
    /// Print the circuit layout or import an external connectome subset.
    Connectome {
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
        #[command(subcommand)]
        action: Option<ConnectomeAction>,
    },
    /// One fly snapshot after a short warm-up.
    Fly {
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
        /// Keep printing a snapshot every interval.
        #[arg(long)]
        watch: bool,
        /// Seconds between watch snapshots.
        #[arg(long, default_value_t = 1)]
        interval_secs: u64,
        /// Snapshots in watch mode (0 = until interrupted).
        #[arg(long, default_value_t = 0)]
        count: u64,
    },
    /// Save or load a full-state checkpoint.
    Checkpoint {
        #[command(subcommand)]
        action: CheckpointAction,
    },
    /// Compare learning against a frozen control over matched seeds.
    LearnBench {
        /// Matched seed pairs.
        #[arg(long, default_value_t = 5)]
        seeds: u32,
        /// Ticks per run.
        #[arg(long, default_value_t = 3000)]
        ticks: u64,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Foraging benchmark: learning fly vs frozen fly vs random walk.
    ForagingBench {
        /// Seeds per food density.
        #[arg(long, default_value_t = 5)]
        seeds: u32,
        /// Episodes (fresh worlds) per arm.
        #[arg(long, default_value_t = fruttyfly_core::FORAGING_EPISODES)]
        episodes: u32,
        /// Ticks per episode.
        #[arg(long, default_value_t = 300)]
        ticks: u64,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Measure simulation cost (ticks/sec, us/tick).
    Bench {
        /// Ticks to time after a 100-tick warm-up.
        #[arg(long, default_value_t = 5000)]
        ticks: u64,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum ConnectomeAction {
    /// Import a FlyWire connectivity subset (Zenodo, CC BY 4.0) and print the derived topology.
    ImportFlywire {
        /// FlyWireSubset JSON (connectivity only - the CC BY-NC annotations are rejected).
        file: PathBuf,
        /// Edge weight per synapse.
        #[arg(long, default_value_t = 1.0)]
        weight_per_synapse: f32,
        /// Machine-readable output (the full ConnectomeConfig).
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum CheckpointAction {
    /// Run the fly, then save its full state.
    Save {
        /// Output JSON path.
        #[arg(long)]
        out: PathBuf,
        /// Ticks before saving.
        #[arg(long, default_value_t = 200)]
        ticks: u64,
    },
    /// Load a checkpoint, keep running and print the result.
    Load {
        /// Input JSON path.
        #[arg(long)]
        input: PathBuf,
        /// Extra ticks after loading.
        #[arg(long, default_value_t = 50)]
        ticks: u64,
    },
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fruttyfly: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::Run {
            ticks,
            verbose,
            train,
            json,
        } => run_fly(cli.seed, ticks, verbose, train, json),
        Command::Train {
            episodes,
            ticks,
            json,
        } => train(cli.seed, episodes, ticks, json),
        Command::Mesh {
            json,
            join,
            polls,
            work,
            interval_secs,
        } => mesh(&cli.hub, json, join, polls, work, interval_secs),
        Command::MeshCompute {
            shards,
            warmup_ticks,
            wait_secs,
            json,
        } => mesh_compute(&cli.hub, cli.seed, shards, warmup_ticks, wait_secs, json),
        Command::MeshForward {
            shards,
            warmup_ticks,
            wait_secs,
            json,
        } => mesh_forward(&cli.hub, cli.seed, shards, warmup_ticks, wait_secs, json),
        Command::Lab {
            port,
            allow_lan,
            token,
        } => lab(cli.seed, &cli.hub, port, allow_lan, token).await,
        Command::Connectome { json, action } => match action {
            Some(ConnectomeAction::ImportFlywire {
                file,
                weight_per_synapse,
                json,
            }) => import_flywire(&file, weight_per_synapse, json),
            None => connectome(cli.seed, json),
        },
        Command::Fly {
            json,
            watch,
            interval_secs,
            count,
        } => snapshot(cli.seed, json, watch, interval_secs, count),
        Command::Checkpoint { action } => checkpoint(cli.seed, action),
        Command::Bench { ticks, json } => bench(cli.seed, ticks, json),
        Command::LearnBench { seeds, ticks, json } => learn_bench(seeds, ticks, json),
        Command::ForagingBench {
            seeds,
            episodes,
            ticks,
            json,
        } => foraging_bench(seeds, episodes, ticks, json),
    }
}

fn run_fly(seed: u64, ticks: u64, verbose: bool, train: bool, json: bool) -> Result<(), String> {
    let mut org = Organism::new(seed);
    if train {
        let ep = org.train_episode(ticks.min(1_000));
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&ep).map_err(|e| e.to_string())?
            );
        } else {
            println!(
                "episode: {} ticks, reward +{:.3}, meals {}, best {}, eps {:.3}",
                ep.ticks,
                ep.reward,
                ep.meals,
                ep.best_affordance.as_str(),
                ep.epsilon
            );
        }
    }
    let mut last = None;
    for i in 0..ticks {
        let r = org.tick();
        if verbose || (i + 1) % 20 == 0 {
            println!(
                "t{} pos ({:+.2},{:+.2}) h {:+.2} energy {:.2} reward {:.3} dopamine {:+.3} kc {}/64 afford {}",
                r.tick,
                r.x,
                r.y,
                r.heading,
                r.energy,
                r.reward,
                r.dopamine,
                r.kc_active,
                r.affordance.as_str()
            );
        }
        last = Some(r);
    }
    if json {
        let v = json!({
            "seed": seed,
            "ticks": ticks,
            "last": last,
            "stats": org.stats,
            "kc_mbon_mean": org.brain.kc_mbon.iter().sum::<f32>() / org.brain.kc_mbon.len().max(1) as f32,
            "policy": Affordance::ALL.iter().map(|a| json!({
                "affordance": a.as_str(),
                "value": org.policy.value(*a),
                "count": org.policy.count(*a),
            })).collect::<Vec<_>>(),
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "summary: reward {:.3}, meals {}, spikes {}, ticks {}",
            org.stats.total_reward, org.stats.meals, org.stats.spikes, org.stats.ticks
        );
    }
    Ok(())
}

fn train(seed: u64, episodes: u32, ticks: u64, json: bool) -> Result<(), String> {
    let mut org = Organism::new(seed);
    let mut reports = Vec::new();
    for i in 0..episodes {
        let ep = org.train_episode(ticks);
        if json {
            reports.push(ep);
        } else {
            println!(
                "episode {i}: {} ticks, reward +{:.3}, meals {}, best {}, eps {:.3}",
                ep.ticks,
                ep.reward,
                ep.meals,
                ep.best_affordance.as_str(),
                ep.epsilon
            );
        }
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&reports).map_err(|e| e.to_string())?
        );
    }
    Ok(())
}

fn mesh(
    hub: &str,
    json: bool,
    join: bool,
    polls: u32,
    work: u32,
    interval_secs: u64,
) -> Result<(), String> {
    if (polls > 0 || work > 0) && !join {
        return Err("--polls/--work need --join (a poll refreshes the joined peer lease)".into());
    }
    let mut client = HubClient::new(UreqTransport::new(hub.to_string()));
    let joined = if join {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get() as u64)
            .unwrap_or(1);
        let ua = format!("gsv-fruttyfly/{}", env!("CARGO_PKG_VERSION"));
        let id = client.join("fruttyfly", &ua, fruttyfly_hub::DEVICE_CLASS, cores, 0)?;
        println!(
            "joined mesh as peer #{id} (device_class {})",
            fruttyfly_hub::DEVICE_CLASS
        );
        Some(id)
    } else {
        None
    };
    let mesh = client.mesh()?;
    let mut poll_stats = None;
    if polls > 0 || work > 0 {
        let mut stats = fruttyfly_hub::PollStats::default();
        for i in 0..polls {
            match client.poll_round(&mut stats) {
                Some(task) => println!("poll {}/{}: task {}", i + 1, polls, task),
                None => println!(
                    "poll {}/{}: {}",
                    i + 1,
                    polls,
                    stats
                        .last_error
                        .as_deref()
                        .unwrap_or("idle (lease refreshed)")
                ),
            }
            if i + 1 < polls && interval_secs > 0 {
                std::thread::sleep(std::time::Duration::from_secs(interval_secs));
            }
        }
        if work > 0 {
            let peer_id = joined.ok_or("--work needs --join")?;
            for i in 0..work {
                match client.poll_round(&mut stats) {
                    Some(task) => {
                        let op = task.get("op").and_then(|v| v.as_str()).unwrap_or("?");
                        let task_id = task.get("task_id").and_then(|v| v.as_str()).unwrap_or("?");
                        match fruttyfly_hub::probe_result(&task, peer_id) {
                            Ok(body) => match client.post_result(&body) {
                                Ok(v) => println!(
                                    "work {}/{}: ran {op} {task_id} -> hub ok {}",
                                    i + 1,
                                    work,
                                    v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false)
                                ),
                                Err(e) => println!(
                                    "work {}/{}: ran {op} {task_id} but post failed: {e}",
                                    i + 1,
                                    work
                                ),
                            },
                            Err(e) => {
                                println!("work {}/{}: skipped {op} {task_id}: {e}", i + 1, work)
                            }
                        }
                    }
                    None => println!(
                        "work {}/{}: idle - {}",
                        i + 1,
                        work,
                        stats
                            .last_error
                            .as_deref()
                            .unwrap_or("no task for this peer")
                    ),
                }
                if i + 1 < work && interval_secs > 0 {
                    std::thread::sleep(std::time::Duration::from_secs(interval_secs));
                }
            }
        }
        if !json {
            if stats.hub_down() {
                println!(
                    "hub unreachable after {} polls - the fly keeps living locally (fail-open)",
                    stats.polls
                );
            } else {
                println!(
                    "poll loop: {} polls, {} tasks, {} idle, {} errors",
                    stats.polls, stats.tasks, stats.idle, stats.errors
                );
            }
        }
        poll_stats = Some(stats);
    }
    if json {
        let v = serde_json::json!({
            "hub": hub,
            "joined_peer_id": joined,
            "mesh": serde_json::to_value(&mesh).map_err(|e| e.to_string())?,
            "polls": poll_stats,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    println!(
        "hub {hub}: alive {} ready_alive {} queued {} done {} failed {}",
        mesh.alive(),
        mesh.ready_alive(),
        mesh.queued,
        mesh.done,
        mesh.failed
    );
    for p in &mesh.peers {
        println!(
            "  #{:<3} {:<12} {:<10} alive={} ready={} age={}s",
            p.peer_id, p.adapter, p.device_class, p.alive, p.ready, p.age_secs
        );
    }
    Ok(())
}

async fn lab(
    seed: u64,
    hub: &str,
    port: u16,
    allow_lan: bool,
    token: Option<String>,
) -> Result<(), String> {
    let lab = fruttyfly_lab::LabState::shared(seed);
    // LAN mode without an explicit token gets a per-session one: the API is
    // never wide open on a non-loopback bind.
    let token = match token {
        Some(t) => Some(t),
        None if allow_lan => Some(generate_token()?),
        None => None,
    };
    if let Ok(mut l) = fruttyfly_lab::LabState::lock(&lab) {
        l.hub = hub.to_string();
        l.token = token.clone();
    }
    let ip = if allow_lan {
        std::net::Ipv4Addr::UNSPECIFIED
    } else {
        std::net::Ipv4Addr::LOCALHOST
    };
    let addr = std::net::SocketAddr::from((ip, port));
    println!("fruttyfly lab on http://{addr}/ (hub {hub})");
    if let Some(t) = &token {
        println!("api token {t} - open http://{addr}/?token={t}");
    }
    fruttyfly_lab::serve(lab, addr)
        .await
        .map_err(|e| format!("serve {addr}: {e}"))
}

/// Session token for the LAN lab: 128 bits of OS CSPRNG entropy
/// (`getrandom`), hex-encoded, printed at startup. Fail-closed: if the OS
/// entropy source errors we refuse to start LAN mode rather than fall back
/// to a guessable time+pid token (the pre-2026-12-18 behaviour).
fn generate_token() -> Result<String, String> {
    let mut buf = [0u8; 16];
    getrandom::fill(&mut buf)
        .map_err(|e| format!("OS entropy unavailable, refusing LAN token: {e}"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// Import a FlyWire connectivity subset and print the derived connectome.
/// License-gated by `FlywireSubset::from_json` (CC BY 4.0 only); no data is
/// copied into the repo - the subset file stays where the owner put it.
fn import_flywire(
    file: &std::path::Path,
    weight_per_synapse: f32,
    json: bool,
) -> Result<(), String> {
    let text =
        std::fs::read_to_string(file).map_err(|e| format!("read {}: {e}", file.display()))?;
    let subset =
        fruttyfly_core::flywire::FlywireSubset::from_json(&text).map_err(|e| e.to_string())?;
    let config = subset
        .to_connectome_config(weight_per_synapse)
        .map_err(|e| e.to_string())?;
    let total_weight: f32 = config.edges.iter().map(|e| e.weight).sum();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "flywire subset: {} neurons, {} edges, dt {:.3} ms, total weight {:.3}",
            config.neurons.len(),
            config.edges.len(),
            config.dt_ms,
            total_weight
        );
        println!("  weight_per_synapse {weight_per_synapse}");
        for n in config.neurons.iter().take(5) {
            println!("  {} ({})", n.name, n.role);
        }
        if config.neurons.len() > 5 {
            println!("  ... {} more", config.neurons.len() - 5);
        }
    }
    Ok(())
}

fn connectome(seed: u64, json: bool) -> Result<(), String> {
    let brain = fruttyfly_core::FlyBrain::new(seed);
    let groups = [
        ("sensory", circuits::SENSORY),
        ("kenyon", circuits::KENYON),
        ("mbon", circuits::MBON),
        ("dan", circuits::DAN),
        ("apl", circuits::APL),
        ("heading", circuits::HEADING),
        ("motor", circuits::MOTOR),
    ];
    if json {
        let v = json!({
            "seed": seed,
            "neurons": brain.net.len(),
            "edges": brain.net.edge_count(),
            "plastic": brain.plastic.len(),
            "kc_sparse": circuits::KC_SPARSE,
            "groups": groups.iter().map(|(n, c)| json!({ "name": n, "count": c })).collect::<Vec<_>>(),
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "fly circuit: {} neurons, {} edges, {} plastic, k-WTA {}/{}",
            brain.net.len(),
            brain.net.edge_count(),
            brain.plastic.len(),
            circuits::KC_SPARSE,
            circuits::KENYON
        );
        for (name, count) in groups {
            println!("  {name:<8} {count}");
        }
    }
    Ok(())
}

fn snapshot(
    seed: u64,
    json: bool,
    watch: bool,
    interval_secs: u64,
    count: u64,
) -> Result<(), String> {
    let mut org = Organism::new(seed);
    let mut n = 0u64;
    loop {
        let reports = org.run(20);
        let last = reports.last().cloned();
        if json {
            let v = json!({
                "seed": seed,
                "tick": org.tick,
                "last": last,
                "meals": org.stats.meals,
                "total_reward": org.stats.total_reward,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
            );
        } else if let Some(r) = last {
            println!(
                "seed {seed} t{} pos ({:+.3},{:+.3}) h {:+.2} energy {:.2} kc {}/64 afford {} reward {:.3}",
                r.tick,
                r.x,
                r.y,
                r.heading,
                r.energy,
                r.kc_active,
                r.affordance.as_str(),
                r.reward
            );
        }
        n += 1;
        if !watch || (count > 0 && n >= count) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(interval_secs.max(1)));
    }
    Ok(())
}

fn checkpoint(seed: u64, action: CheckpointAction) -> Result<(), String> {
    match action {
        CheckpointAction::Save { out, ticks } => {
            let mut org = Organism::new(seed);
            let _ = org.run(ticks);
            org.save(&out)
                .map_err(|e| format!("save {}: {e}", out.display()))?;
            println!(
                "saved {} - seed {seed}, tick {}, reward {:.3}, meals {}",
                out.display(),
                org.tick,
                org.stats.total_reward,
                org.stats.meals
            );
        }
        CheckpointAction::Load { input, ticks } => {
            let mut org = Organism::load(&input)?;
            let before = org.tick;
            let _ = org.run(ticks);
            println!(
                "loaded {} - tick {before} -> {}, reward {:.3}, meals {}, pos ({:+.3},{:+.3})",
                input.display(),
                org.tick,
                org.stats.total_reward,
                org.stats.meals,
                org.body.x,
                org.body.y
            );
        }
    }
    Ok(())
}

fn learn_bench(seeds: u32, ticks: u64, json: bool) -> Result<(), String> {
    let b = fruttyfly_core::run_learning_benchmark(seeds, ticks);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&b).map_err(|e| e.to_string())?
        );
    } else {
        println!("matched pairs: {} seeds x {} ticks", b.seeds, b.ticks);
        println!(
            "trained: reward {:.3}, meals {}, weight drift {:.4}",
            b.trained_reward, b.trained_meals, b.trained_weight_drift
        );
        println!(
            "control: reward {:.3}, meals {}, weight drift {:.4}",
            b.control_reward, b.control_meals, b.control_weight_drift
        );
        println!("verdict: {}", b.verdict);
    }
    Ok(())
}

/// Ship the fly's learned KC->MBON slab to the mesh and verify it against the
/// local product. This is the "mesh compute backend" of FF-5: chunk upload ->
/// register tensor -> weights_matvec -> hub-verified shard results -> compare.
fn mesh_compute(
    hub: &str,
    seed: u64,
    shards: usize,
    warmup_ticks: u64,
    wait_secs: u64,
    json: bool,
) -> Result<(), String> {
    let shards = shards.max(1);
    // 1. One real fly: learned KC->MBON slab plus a real KC code.
    let mut org = Organism::new(seed);
    let mut x: Option<Vec<f32>> = None;
    for _ in 0..warmup_ticks.max(1) {
        org.tick();
        if org.brain.kc_spikes.iter().any(|s| *s) {
            x = Some(
                org.brain
                    .kc_spikes
                    .iter()
                    .map(|s| if *s { 1.0 } else { 0.0 })
                    .collect(),
            );
        }
    }
    let x = x.ok_or_else(|| {
        format!("no KC activity in {warmup_ticks} warm-up ticks; raise --warmup-ticks")
    })?;
    let w = org.brain.kc_mbon.clone();
    let rows = circuits::MBON;
    let cols = circuits::KENYON;
    let local = fruttyfly_core::dense_matvec(&w, rows, cols, &x);
    let kc_active = x.iter().filter(|v| **v > 0.0).count();

    // 2. Join and bootstrap with a light probe op (the proof-gate warm-up).
    let mut client = HubClient::new(UreqTransport::new(hub.to_string()));
    let cores = std::thread::available_parallelism()
        .map(|n| n.get() as u64)
        .unwrap_or(1);
    let peer_id = client.join(
        "fruttyfly",
        &format!("gsv-fruttyfly/{}", env!("CARGO_PKG_VERSION")),
        fruttyfly_hub::DEVICE_CLASS,
        cores,
        0,
    )?;
    // Light probe op: warms the task pipeline before the real slab. It does
    // not make *this* peer ready - the hub routes to proven peers first.
    let probe =
        client.enqueue(&serde_json::json!({ "op": "matmul64", "iters": 1, "shards": 2 }))?;
    let probe_route = probe.get("route_peer").and_then(|v| v.as_u64());
    // Non-weight ops may ignore `shards` and come back as a single task with
    // no group id; then the mesh done counter is the only read-back.
    let probe_group = probe
        .get("group_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let done_before = client.mesh().map(|m| m.done).unwrap_or(0);
    let probe_started = std::time::Instant::now();
    let mut probe_done = false;
    while probe_started.elapsed().as_secs() < 30 {
        let settled = if probe_group.is_empty() {
            client.mesh().map(|m| m.done > done_before).unwrap_or(false)
        } else {
            matches!(client.group_results(&probe_group), Ok(r) if r.complete(2))
        };
        if settled {
            probe_done = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }

    // 3. Upload the slab and register it under a stable tensor name.
    let bytes = fruttyfly_hub::ops::f32_le_bytes(&w);
    let mut chunks = Vec::new();
    for slice in fruttyfly_hub::ops::chunk_slices(&bytes, fruttyfly_hub::ops::DEFAULT_CHUNK_BYTES) {
        chunks.push(client.upload_chunk(slice)?);
    }
    client.register_tensor("fruttyfly.kc_mbon", &[rows as u64, cols as u64], &chunks)?;

    // 4. Enqueue the real slab.
    let started = std::time::Instant::now();
    let enq = client.dispatch_matvec("fruttyfly.kc_mbon", shards, &x)?;
    let group = enq
        .get("group_id")
        .and_then(|v| v.as_str())
        .ok_or("enqueue response without group_id")?
        .to_string();

    // 5. Wait for the verified shards, tolerant of transient hub errors.
    let mut latest = fruttyfly_hub::GroupResults::default();
    let mut last_error: Option<String> = None;
    let deadline = wait_secs.max(1);
    let mut waited = 0u64;
    loop {
        match client.group_results(&group) {
            Ok(g) => {
                latest = g;
                if latest.complete(shards) {
                    break;
                }
            }
            Err(e) => last_error = Some(e),
        }
        if waited >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        waited += 1;
    }
    let mesh_secs = started.elapsed().as_secs_f64();
    let complete = latest.complete(shards);

    // 6. Local-vs-mesh comparison and the local matvec micro-benchmark.
    let assembled = latest.assembled();
    let local_err = fruttyfly_core::max_abs_diff(&assembled, &local);
    let iters = 10_000u32;
    let t = std::time::Instant::now();
    let mut acc = 0.0f32;
    for _ in 0..iters {
        acc += fruttyfly_core::dense_matvec(&w, rows, cols, &x)[0];
    }
    std::hint::black_box(acc);
    let local_us = t.elapsed().as_secs_f64() * 1e6 / f64::from(iters);

    let report = serde_json::json!({
        "hub": hub,
        "peer_id": peer_id,
        "device_class": fruttyfly_hub::DEVICE_CLASS,
        "slab": {
            "tensor": "fruttyfly.kc_mbon",
            "rows": rows,
            "cols": cols,
            "bytes": bytes.len(),
            "chunks": chunks.len(),
        },
        "kc_active": kc_active,
        "probe": {
            "group": probe_group,
            "route_peer": probe_route,
            "done_within_30s": probe_done,
        },
        "group": group,
        "shards": shards,
        "shards_done": latest.shards_done,
        "complete": complete,
        "shard_results": latest.results.iter().map(|r| serde_json::json!({
            "shard": r.shard_index,
            "peer_id": r.peer_id,
            "rows": [r.row_start, r.row_end],
            "max_err_model": r.max_err_model,
            "elapsed_ms": r.elapsed_ms,
        })).collect::<Vec<_>>(),
        "hub_max_err_model": latest.max_err_model(),
        "local_max_err": local_err,
        "mesh_secs": mesh_secs,
        "local_matvec_us": local_us,
        "last_error": last_error,
    });
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    println!(
        "mesh compute: peer #{peer_id} ({}) on {hub}",
        fruttyfly_hub::DEVICE_CLASS
    );
    println!(
        "  slab fruttyfly.kc_mbon {rows}x{cols} = {} B in {} chunk(s), KC active {kc_active}",
        bytes.len(),
        chunks.len()
    );
    println!("  probe matmul64: route {probe_route:?}, done within 30 s: {probe_done}");
    println!(
        "  group {group}: {}/{shards} shards, complete={complete}, mesh wall {mesh_secs:.2} s",
        latest.shards_done
    );
    for r in &latest.results {
        println!(
            "    shard {} rows {}..{} peer {:?} hub max_err {:.3e} ({:.1} ms)",
            r.shard_index, r.row_start, r.row_end, r.peer_id, r.max_err_model, r.elapsed_ms
        );
    }
    println!(
        "  hub-verified max_err_model {:.3e} (horizon 1e-2) - local-vs-mesh max_err {:.3e}",
        latest.max_err_model(),
        local_err
    );
    println!(
        "  local matvec {local_us:.2} us vs mesh round-trip {:.0} ms ({:.0}x)",
        mesh_secs * 1000.0,
        mesh_secs * 1e6 / local_us.max(1e-9)
    );
    if let Some(e) = &last_error {
        println!("  last transient hub error: {e}");
    }
    if !complete {
        println!("  INCOMPLETE: the group did not finish within {wait_secs} s");
    }
    Ok(())
}

/// Distributed forward (MB-2): cut the fly's propagation matrix into one slab
/// per population, run each slab as its own mesh matvec group, gather the
/// verified partial currents and assemble them locally. The spike assembly
/// (k-WTA + fire) stays in the fly and is compared with the plain local brain.
///
/// The `weights_matvec_block` lane cannot carry the values back today (the hub
/// keeps only `max_err_model` for block tasks and routes them to browser peers
/// only), so the forward uses per-population `weights_matvec` groups.
fn mesh_forward(
    hub: &str,
    seed: u64,
    shards: usize,
    warmup_ticks: u64,
    wait_secs: u64,
    json: bool,
) -> Result<(), String> {
    // 1. One real fly: keep the richest spike vector of the warm-up window
    //    (a one-spike tick would make most population slabs trivial zeros).
    let mut org = Organism::new(seed);
    let mut spikes: Option<Vec<bool>> = None;
    let mut best_active = 0;
    for _ in 0..warmup_ticks.max(1) {
        org.tick();
        let last = org.brain.net.last_spikes();
        let active = last.iter().filter(|s| **s).count();
        if active > best_active {
            best_active = active;
            spikes = Some(last.to_vec());
        }
    }
    let spikes = spikes.ok_or_else(|| {
        format!("no spikes in {warmup_ticks} warm-up ticks; raise --warmup-ticks")
    })?;
    let x = fruttyfly_hub::forward::spikes_f32(&spikes);
    let dim = circuits::TOTAL;
    let w = org.brain.propagate_matrix();
    let ranges = org.brain.groups.population_ranges();
    let slabs = fruttyfly_hub::forward::slabs_from_matrix(&w, dim, &ranges);

    // 2. Local reference: the same W*x, then the local fire path.
    let local_currents = fruttyfly_core::dense_matvec(&w, dim, dim, &x);
    let kc_range = org.brain.groups.kenyon_range();
    let mut local_c = local_currents.clone();
    circuits::kwta_in_place(&mut local_c[kc_range.clone()], circuits::KC_SPARSE);
    let local_spikes = org.brain.net.clone().fire(&local_c);

    // 3. Only populations with at least two rows can form a hub group: a
    //    single-shard task has no group id, so the one-cell APL stays local.
    let mesh_slabs: Vec<_> = slabs.iter().filter(|s| s.rows >= 2).cloned().collect();
    let local_pops: Vec<_> = slabs
        .iter()
        .filter(|s| s.rows < 2)
        .map(|s| json!({ "name": s.name, "rows": s.rows, "reason": "single row is a single task, not a group" }))
        .collect();

    // 4. Join the mesh and run one distributed forward round.
    let mut client = HubClient::new(UreqTransport::new(hub.to_string()));
    let cores = std::thread::available_parallelism()
        .map(|n| n.get() as u64)
        .unwrap_or(1);
    let peer_id = client.join(
        "fruttyfly",
        &format!("gsv-fruttyfly/{}", env!("CARGO_PKG_VERSION")),
        fruttyfly_hub::DEVICE_CLASS,
        cores,
        0,
    )?;
    let started = std::time::Instant::now();
    let report =
        fruttyfly_hub::forward::distributed_forward(&client, &mesh_slabs, &x, shards, wait_secs)?;
    let wall_s = started.elapsed().as_secs_f64();

    // 5. Assemble: local currents everywhere, mesh partials where a peer
    //    returned them. Then compare currents and the spike vector.
    let mut assembled = local_currents.clone();
    for p in &report.populations {
        for (i, v) in p.partial.iter().take(p.rows).enumerate() {
            assembled[p.offset + i] = *v;
        }
    }
    let local_err = fruttyfly_core::max_abs_diff(&assembled, &local_currents);
    let mut mesh_c = assembled.clone();
    circuits::kwta_in_place(&mut mesh_c[kc_range], circuits::KC_SPARSE);
    let mesh_spikes = org.brain.net.clone().fire(&mesh_c);
    let differing = local_spikes
        .iter()
        .zip(&mesh_spikes)
        .filter(|(a, b)| a != b)
        .count();

    // 6. Local propagate micro-benchmark for the honest latency ratio.
    let iters = 10_000u32;
    let t = std::time::Instant::now();
    let mut acc = 0.0f32;
    for _ in 0..iters {
        acc += fruttyfly_core::dense_matvec(&w, dim, dim, &x)[0];
    }
    std::hint::black_box(acc);
    let local_us = t.elapsed().as_secs_f64() * 1e6 / f64::from(iters);

    let v = json!({
        "hub": hub,
        "peer_id": peer_id,
        "device_class": fruttyfly_hub::DEVICE_CLASS,
        "spikes_active": spikes.iter().filter(|s| **s).count(),
        "populations": report.populations,
        "local_populations": local_pops.clone(),
        "complete": report.complete(),
        "hub_max_err_model": report.max_err_model(),
        "mesh_peers": report.peers(),
        "local_max_err": local_err,
        "spike_vector": {
            "local_active": local_spikes.iter().filter(|s| **s).count(),
            "mesh_active": mesh_spikes.iter().filter(|s| **s).count(),
            "differing": differing,
        },
        "wall_secs": wall_s,
        "distributed_tick_ms": wall_s * 1000.0,
        "local_propagate_us": local_us,
    });
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    println!(
        "mesh forward: peer #{peer_id} ({}) on {hub} - {} active spikes over {} neurons",
        fruttyfly_hub::DEVICE_CLASS,
        spikes.iter().filter(|s| **s).count(),
        dim
    );
    println!(
        "  {:>9} {:>5} {:>4} {:>4} {:>4}  {:>10}  {:>10}  group",
        "population", "rows", "shr", "dsh", "done", "hub max_err", "wait secs"
    );
    for p in &report.populations {
        println!(
            "  {:>9} {:>5} {:>4} {:>4} {:>4}  {:>10.3e}  {:>10}  {} peers {:?}",
            p.name,
            p.rows,
            p.shards,
            p.shards_done,
            p.complete,
            p.max_err_model,
            p.waited_secs,
            p.group,
            p.peers
        );
    }
    println!(
        "  assembled max_err vs local {local_err:.3e} (horizon 1e-2) - hub-verified {:.3e}",
        report.max_err_model()
    );
    for lp in &local_pops {
        println!(
            "  local: {} ({} rows) - {}",
            lp["name"], lp["rows"], lp["reason"]
        );
    }
    println!(
        "  spike vector: local {} active, mesh {} active, differing {}",
        local_spikes.iter().filter(|s| **s).count(),
        mesh_spikes.iter().filter(|s| **s).count(),
        differing
    );
    println!(
        "  distributed tick {:.0} ms vs local propagate {local_us:.2} us ({:.0}x)",
        wall_s * 1000.0,
        wall_s * 1e6 / local_us.max(1e-9)
    );
    if !report.complete() {
        println!("  INCOMPLETE: a population group did not finish within {wait_secs} s");
    }
    for p in &report.populations {
        if let Some(e) = &p.last_error {
            println!("  {} last transient hub error: {e}", p.name);
        }
    }
    Ok(())
}

fn foraging_bench(seeds: u32, episodes: u32, ticks: u64, json: bool) -> Result<(), String> {
    let b = fruttyfly_core::run_foraging_benchmark(seeds, episodes, ticks);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&b).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    println!(
        "foraging: {} seeds x {} episodes x {} ticks per arm (reward = mean per run, meals = total)",
        b.seeds, b.episodes, b.ticks
    );
    println!(
        "{:>4}  {:>7}  {:>7}  {:>7}  {:>9}  {:>9}  {:>9}  verdict",
        "food", "learn", "frozen", "random", "meals l", "meals f", "meals r"
    );
    for r in &b.rows {
        println!(
            "{:>4}  {:>7.3}  {:>7.3}  {:>7.3}  {:>9}  {:>9}  {:>9}  {}",
            r.food,
            r.trained_reward,
            r.frozen_reward,
            r.random_reward,
            r.trained_meals,
            r.frozen_meals,
            r.random_meals,
            r.verdict
        );
    }
    for r in &b.rows {
        println!(
            "  food {} curve: learn {:?} frozen {:?} random {:?}",
            r.food, r.trained_curve, r.frozen_curve, r.random_curve
        );
    }
    Ok(())
}

fn bench(seed: u64, ticks: u64, json: bool) -> Result<(), String> {
    let ticks = ticks.max(1);
    let mut org = Organism::new(seed);
    org.run(100); // warm-up: caches and neuron state
    let start = std::time::Instant::now();
    org.run(ticks);
    let secs = start.elapsed().as_secs_f64().max(1e-9);
    let us_per_tick = secs * 1e6 / ticks as f64;
    let ticks_per_sec = ticks as f64 / secs;
    if json {
        let v = json!({
            "seed": seed,
            "ticks": ticks,
            "elapsed_s": secs,
            "us_per_tick": us_per_tick,
            "ticks_per_sec": ticks_per_sec,
            "meals": org.stats.meals,
            "spikes": org.stats.spikes,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "{ticks} ticks in {secs:.3}s = {us_per_tick:.1} us/tick ({ticks_per_sec:.0} ticks/s) - meals {}",
            org.stats.meals
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn generated_token_is_128_bit_hex_and_unique() {
        let a = generate_token().expect("os entropy");
        let b = generate_token().expect("os entropy");
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn run_parses_with_defaults() {
        let cli = Cli::try_parse_from(["fruttyfly", "run"]).unwrap();
        assert_eq!(cli.seed, 7);
        assert!(matches!(
            cli.command,
            Command::Run {
                ticks: 200,
                verbose: false,
                train: false,
                json: false
            }
        ));
    }

    #[test]
    fn global_hub_and_seed_apply_to_subcommands() {
        let cli = Cli::try_parse_from([
            "fruttyfly",
            "--hub",
            "http://127.0.0.1:9999",
            "--seed",
            "42",
            "mesh",
            "--json",
        ])
        .unwrap();
        assert_eq!(cli.seed, 42);
        assert_eq!(cli.hub, "http://127.0.0.1:9999");
        assert!(matches!(
            cli.command,
            Command::Mesh {
                json: true,
                join: false,
                polls: 0,
                work: 0,
                interval_secs: 15
            }
        ));
    }

    #[test]
    fn mesh_parses_join_and_polls() {
        let cli = Cli::try_parse_from([
            "fruttyfly",
            "mesh",
            "--join",
            "--polls",
            "2",
            "--interval-secs",
            "1",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::Mesh {
                json: false,
                join: true,
                polls: 2,
                work: 0,
                interval_secs: 1
            }
        ));
    }

    #[test]
    fn lab_parses_port() {
        let cli = Cli::try_parse_from(["fruttyfly", "lab", "--port", "9781"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Lab {
                port: 9781,
                allow_lan: false,
                token: None
            }
        ));
        let lan = Cli::try_parse_from(["fruttyfly", "lab", "--allow-lan", "--token", "deadbeef"])
            .unwrap();
        assert!(matches!(
            lan.command,
            Command::Lab {
                port: 9781,
                allow_lan: true,
                token: Some(_)
            }
        ));
    }

    #[test]
    fn learn_bench_parses_defaults() {
        let cli = Cli::try_parse_from(["fruttyfly", "learn-bench"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::LearnBench {
                seeds: 5,
                ticks: 3000,
                json: false
            }
        ));
    }

    #[test]
    fn foraging_bench_parses_defaults() {
        let cli = Cli::try_parse_from(["fruttyfly", "foraging-bench"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::ForagingBench {
                seeds: 5,
                episodes: fruttyfly_core::FORAGING_EPISODES,
                ticks: 300,
                json: false
            }
        ));
        let json = Cli::try_parse_from([
            "fruttyfly",
            "foraging-bench",
            "--seeds",
            "2",
            "--episodes",
            "3",
            "--json",
        ])
        .unwrap();
        assert!(matches!(
            json.command,
            Command::ForagingBench {
                seeds: 2,
                episodes: 3,
                ticks: 300,
                json: true
            }
        ));
    }

    #[test]
    fn mesh_compute_parses_defaults() {
        let cli = Cli::try_parse_from(["fruttyfly", "mesh-compute"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::MeshCompute {
                shards: 2,
                warmup_ticks: 1000,
                wait_secs: 90,
                json: false
            }
        ));
    }

    #[test]
    fn fly_watch_parses() {
        let cli = Cli::try_parse_from([
            "fruttyfly",
            "fly",
            "--watch",
            "--count",
            "2",
            "--interval-secs",
            "0",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::Fly {
                json: false,
                watch: true,
                interval_secs: 0,
                count: 2
            }
        ));
    }

    #[test]
    fn train_parses_json() {
        let cli = Cli::try_parse_from(["fruttyfly", "train", "--json"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Train {
                episodes: 4,
                ticks: 200,
                json: true
            }
        ));
    }

    #[test]
    fn checkpoint_save_and_load_roundtrip() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/cli-checkpoint.json");
        checkpoint(
            7,
            CheckpointAction::Save {
                out: path.clone(),
                ticks: 50,
            },
        )
        .unwrap();
        assert!(path.exists());
        checkpoint(
            7,
            CheckpointAction::Load {
                input: path.clone(),
                ticks: 10,
            },
        )
        .unwrap();
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn bench_parses_ticks_and_json() {
        let cli = Cli::try_parse_from(["fruttyfly", "bench", "--ticks", "123", "--json"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Bench {
                ticks: 123,
                json: true
            }
        ));
        let default = Cli::try_parse_from(["fruttyfly", "bench"]).unwrap();
        assert!(matches!(
            default.command,
            Command::Bench {
                ticks: 5000,
                json: false
            }
        ));
    }
}
