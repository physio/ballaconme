//! `ballaconme-server`: serves the colleagues' server, or runs one admin command on its data.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use server::ports::{KeyId, KeyLabel, SystemClock};
use server::{
    DataDir, HEALTH_TIMEOUT, PublicHost, Storage, analyses_table, analysis_key, check_health,
    keys_table, recover, serve, shutdown_signal, stats_text,
};

/// The colleagues' server of Ballaconme: keeps shared analyses for invited teachers.
#[derive(Debug, Parser)]
#[command(name = "ballaconme-server", version)]
struct Cli {
    /// The data folder: the index and the analysis files.
    #[arg(
        long,
        env = "BALLACONME_DATA_DIR",
        default_value = "data",
        global = true
    )]
    data_dir: PathBuf,
    /// The most gigabytes (10^9 bytes) of analysis files.
    #[arg(long, env = "BALLACONME_QUOTA_GB", default_value_t = 20, global = true)]
    quota_gb: u64,
    /// The address to listen on.
    #[arg(
        long,
        env = "BALLACONME_LISTEN",
        default_value = "0.0.0.0:8080",
        global = true
    )]
    listen: SocketAddr,
    /// What to do: serve when none is given.
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Serve the API until Ctrl+C or SIGTERM.
    Serve,
    /// Manage the access keys.
    #[command(subcommand)]
    Keys(KeysCommand),
    /// Manage the stored analyses.
    #[command(subcommand)]
    Analyses(AnalysesCommand),
    /// Copy the index (online) and the new analysis files into a folder.
    Backup {
        /// The backup folder.
        folder: PathBuf,
    },
    /// Count keys, analyses, downloads and the disk used.
    Stats,
    /// Check that the server listening on this machine answers: the container's health check.
    Health,
}

#[derive(Debug, Subcommand)]
enum KeysCommand {
    /// Make an access key and print its invitation line, once.
    #[command(alias = "add")]
    Create {
        /// Initials and school, never a full name, such as "MG – Liceo X".
        #[arg(long)]
        label: String,
        /// The host name teachers reach the server at, for the invitation line.
        #[arg(long, env = "BALLACONME_PUBLIC_HOST")]
        public_host: String,
    },
    /// List the access keys.
    List,
    /// Revoke an access key.
    Revoke {
        /// The key's id, from `keys list`.
        id: i64,
        /// Also delete every analysis the key uploaded.
        #[arg(long)]
        delete_uploads: bool,
    },
    /// Erase an access key's label, revoking it.
    Forget {
        /// The key's id, from `keys list`.
        id: i64,
    },
}

#[derive(Debug, Subcommand)]
enum AnalysesCommand {
    /// List the stored analyses, the most recently shared first.
    List {
        /// Only those this key uploaded.
        #[arg(long)]
        key: Option<i64>,
        /// Only the hidden ones.
        #[arg(long)]
        hidden: bool,
    },
    /// Hide an analysis: never listed or served, and not uploaded again.
    Hide {
        /// The analysis key.
        key: String,
    },
    /// Show a hidden analysis again.
    Show {
        /// The analysis key.
        key: String,
    },
    /// Delete an analysis: it may then be uploaded again.
    Delete {
        /// The analysis key.
        key: String,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let quota_bytes = cli.quota_gb.saturating_mul(1_000_000_000);
    let data = DataDir::new(&cli.data_dir);
    let result = match cli.command.unwrap_or(Command::Serve) {
        Command::Serve => run_server(&data, cli.listen, quota_bytes),
        Command::Health => {
            check_health(cli.listen, HEALTH_TIMEOUT).map_err(|error| error.to_string())
        }
        command => run_admin(&data, quota_bytes, command),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ballaconme-server: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Serves the API on two worker threads, logging to standard output.
fn run_server(data: &DataDir, listen: SocketAddr, quota_bytes: u64) -> Result<(), String> {
    tracing_subscriber::fmt()
        .with_target(false)
        .with_writer(std::io::stdout)
        .init();
    let storage = Storage::open(data).map_err(|error| error.to_string())?;
    let service = storage.service(Arc::new(SystemClock), quota_bytes);
    recover(&service).map_err(|error| error.to_string())?;
    let api = server::api(service);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(16)
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(listen)
            .await
            .map_err(|error| format!("cannot listen on {listen}: {error}"))?;
        tracing::info!(
            version = server::http::SERVER_VERSION,
            "serving on {listen}"
        );
        serve(listener, api, shutdown_signal())
            .await
            .map_err(|error| error.to_string())
    })
}

/// Runs one admin command, printing its result. It never cleans up the data folder, since
/// the server may be writing to it.
fn run_admin(data: &DataDir, quota_bytes: u64, command: Command) -> Result<(), String> {
    let storage = Storage::open(data).map_err(|error| error.to_string())?;
    let admin = storage.admin(Arc::new(SystemClock), quota_bytes);
    let text = |error: server::AdminError| error.to_string();
    match command {
        Command::Serve => unreachable!("served by run_server"),
        Command::Health => unreachable!("checked by check_health"),
        Command::Keys(KeysCommand::Create { label, public_host }) => {
            let label = KeyLabel::new(&label).map_err(|error| error.to_string())?;
            let host = PublicHost::new(&public_host).map_err(|error| error.to_string())?;
            let invitation = admin.create_key(&label, &host).map_err(text)?;
            println!(
                "Access key {} made for \"{}\". Give the teacher this invitation; it is shown only once:\n{}",
                invitation.id,
                label.as_str(),
                invitation.line
            );
        }
        Command::Keys(KeysCommand::List) => {
            print!("{}", keys_table(&admin.keys().map_err(text)?));
        }
        Command::Keys(KeysCommand::Revoke { id, delete_uploads }) => {
            let deleted = admin.revoke_key(KeyId(id), delete_uploads).map_err(text)?;
            println!("Access key {id} revoked; {deleted} analyses deleted.");
        }
        Command::Keys(KeysCommand::Forget { id }) => {
            admin.forget_key(KeyId(id)).map_err(text)?;
            println!("Access key {id} revoked and its label erased.");
        }
        Command::Analyses(AnalysesCommand::List { key, hidden }) => {
            let analyses = admin.analyses(key.map(KeyId), hidden).map_err(text)?;
            print!("{}", analyses_table(&analyses));
        }
        Command::Analyses(AnalysesCommand::Hide { key }) => {
            admin
                .set_hidden(analysis_key(&key).map_err(text)?, true)
                .map_err(text)?;
            println!("Analysis hidden.");
        }
        Command::Analyses(AnalysesCommand::Show { key }) => {
            admin
                .set_hidden(analysis_key(&key).map_err(text)?, false)
                .map_err(text)?;
            println!("Analysis shown again.");
        }
        Command::Analyses(AnalysesCommand::Delete { key }) => {
            admin
                .delete(analysis_key(&key).map_err(text)?)
                .map_err(text)?;
            println!("Analysis deleted.");
        }
        Command::Backup { folder } => {
            let backup = admin.back_up(&folder).map_err(text)?;
            println!(
                "Index copied to {}; {} new analysis files copied.",
                backup.index.display(),
                backup.copied
            );
        }
        Command::Stats => {
            let (stats, quota) = admin.stats().map_err(text)?;
            print!("{}", stats_text(&stats, quota));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("ballaconme-server").chain(arguments.iter().copied()))
            .unwrap()
    }

    #[test]
    fn serves_by_default_with_the_default_folder_quota_and_address() {
        let cli = parse(&[]);
        assert!(cli.command.is_none());
        assert_eq!(cli.data_dir, PathBuf::from("data"));
        assert_eq!(cli.quota_gb, 20);
        assert_eq!(cli.listen, "0.0.0.0:8080".parse().unwrap());
    }

    #[test]
    fn reads_the_global_options_after_a_command() {
        let cli = parse(&["stats", "--data-dir", "/srv/data", "--quota-gb", "5"]);
        assert!(matches!(cli.command, Some(Command::Stats)));
        assert_eq!(cli.data_dir, PathBuf::from("/srv/data"));
        assert_eq!(cli.quota_gb, 5);
    }

    #[test]
    fn creates_a_key_with_a_label_and_a_host_also_as_add() {
        for verb in ["create", "add"] {
            let cli = parse(&[
                "keys",
                verb,
                "--label",
                "MG – Liceo X",
                "--public-host",
                "h.example",
            ]);
            let Some(Command::Keys(KeysCommand::Create { label, public_host })) = cli.command
            else {
                panic!("not keys create");
            };
            assert_eq!(
                (label.as_str(), public_host.as_str()),
                ("MG – Liceo X", "h.example")
            );
        }
    }

    #[test]
    fn revokes_with_or_without_deleting_the_uploads() {
        let cli = parse(&["keys", "revoke", "3", "--delete-uploads"]);
        assert!(matches!(
            cli.command,
            Some(Command::Keys(KeysCommand::Revoke {
                id: 3,
                delete_uploads: true
            }))
        ));
        let cli = parse(&["keys", "revoke", "3"]);
        assert!(matches!(
            cli.command,
            Some(Command::Keys(KeysCommand::Revoke {
                id: 3,
                delete_uploads: false
            }))
        ));
    }

    #[test]
    fn checks_the_health_of_the_server_on_the_listen_address() {
        let cli = parse(&["health", "--listen", "0.0.0.0:9090"]);
        assert!(matches!(cli.command, Some(Command::Health)));
        assert_eq!(cli.listen, "0.0.0.0:9090".parse().unwrap());
        let unused = std::net::TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let error = check_health(unused, HEALTH_TIMEOUT).unwrap_err();
        assert!(error.to_string().starts_with("the server is unreachable"));
    }

    #[test]
    fn refuses_a_key_without_a_label_or_an_unknown_command() {
        let base = ["ballaconme-server"];
        assert!(Cli::try_parse_from(base.iter().chain(&["keys", "create"])).is_err());
        assert!(Cli::try_parse_from(base.iter().chain(&["keys", "revoke", "x"])).is_err());
        assert!(Cli::try_parse_from(base.iter().chain(&["drop-everything"])).is_err());
    }

    #[test]
    fn runs_the_admin_commands_on_a_data_folder() {
        let folder = tempfile::tempdir().unwrap();
        let data = DataDir::new(folder.path());
        let create = Command::Keys(KeysCommand::Create {
            label: "MG – Liceo X".into(),
            public_host: "ballaconme.192-0-2-1.sslip.io".into(),
        });
        run_admin(&data, 1_000, create).unwrap();
        run_admin(&data, 1_000, Command::Keys(KeysCommand::List)).unwrap();
        run_admin(&data, 1_000, Command::Stats).unwrap();
        let backup = Command::Backup {
            folder: folder.path().join("backup"),
        };
        run_admin(&data, 1_000, backup).unwrap();
        let revoke = Command::Keys(KeysCommand::Revoke {
            id: 1,
            delete_uploads: true,
        });
        run_admin(&data, 1_000, revoke).unwrap();
        run_admin(&data, 1_000, Command::Keys(KeysCommand::Forget { id: 1 })).unwrap();
        let hide = Command::Analyses(AnalysesCommand::Hide {
            key: "0".repeat(64),
        });
        assert_eq!(
            run_admin(&data, 1_000, hide),
            Err("there is no analysis of this key".to_owned())
        );
        let delete = Command::Analyses(AnalysesCommand::Delete { key: "x".into() });
        assert!(run_admin(&data, 1_000, delete).is_err());
        let bad_host = Command::Keys(KeysCommand::Create {
            label: "A".into(),
            public_host: "https://example.org".into(),
        });
        assert!(run_admin(&data, 1_000, bad_host).is_err());
    }
}
