//! `fruttyfly` - the fly's command line and console.
//!
//! Every command is a thin adapter over the library crates: the CLI owns no
//! simulation logic, it only formats and dispatches.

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
        /// Seconds between polls.
        #[arg(long, default_value_t = 15)]
        interval_secs: u64,
    },
    /// Serve the web lab.
    Lab {
        /// Loopback port.
        #[arg(long, default_value_t = 9781)]
        port: u16,
        /// Bind all interfaces instead of loopback.
        #[arg(long)]
        allow_lan: bool,
    },
    /// Print the circuit layout.
    Connectome {
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// One fly snapshot after a short warm-up.
    Fly {
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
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
        Command::Train { episodes, ticks } => train(cli.seed, episodes, ticks),
        Command::Mesh {
            json,
            join,
            polls,
            interval_secs,
        } => mesh(&cli.hub, json, join, polls, interval_secs),
        Command::Lab { port, allow_lan } => lab(cli.seed, &cli.hub, port, allow_lan).await,
        Command::Connectome { json } => connectome(cli.seed, json),
        Command::Fly { json } => snapshot(cli.seed, json),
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

fn train(seed: u64, episodes: u32, ticks: u64) -> Result<(), String> {
    let mut org = Organism::new(seed);
    for i in 0..episodes {
        let ep = org.train_episode(ticks);
        println!(
            "episode {i}: {} ticks, reward +{:.3}, meals {}, best {}, eps {:.3}",
            ep.ticks,
            ep.reward,
            ep.meals,
            ep.best_affordance.as_str(),
            ep.epsilon
        );
    }
    Ok(())
}

fn mesh(hub: &str, json: bool, join: bool, polls: u32, interval_secs: u64) -> Result<(), String> {
    if polls > 0 && !join {
        return Err("--polls needs --join (a poll refreshes the joined peer lease)".into());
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
    if polls > 0 {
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

async fn lab(seed: u64, hub: &str, port: u16, allow_lan: bool) -> Result<(), String> {
    let lab = fruttyfly_lab::LabState::shared(seed);
    if let Ok(mut l) = fruttyfly_lab::LabState::lock(&lab) {
        l.hub = hub.to_string();
    }
    let ip = if allow_lan {
        std::net::Ipv4Addr::UNSPECIFIED
    } else {
        std::net::Ipv4Addr::LOCALHOST
    };
    let addr = std::net::SocketAddr::from((ip, port));
    println!("fruttyfly lab on http://{addr}/ (hub {hub})");
    fruttyfly_lab::serve(lab, addr)
        .await
        .map_err(|e| format!("serve {addr}: {e}"))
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

fn snapshot(seed: u64, json: bool) -> Result<(), String> {
    let mut org = Organism::new(seed);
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
                allow_lan: false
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
