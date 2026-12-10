use clap::{Parser, Subcommand, ValueEnum};
use std::{
    collections::HashSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

mod data;
mod discord;
mod generate;

const UNICODE_URL: &str = "https://www.unicode.org/Public/emoji/latest/emoji-test.txt";
const DISCORD_URL: &str = "https://raw.githubusercontent.com/Paillat-dev/discord-emojis/refs/heads/master/build/emojis.json";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(
    version,
    about = "Generate Discord emoji replacement stylesheets",
    long_about = "\
                Generate Discord emoji replacement stylesheets from Unicode, Discord, Fluent, and Noto data.\n\
                Run the stages in order: data, discord, generate. Use debug to inspect Unicode entries not included in the Discord-supported mapping.\
                ",
    after_help = "\
                Defaults:\n\
                Fluent sources:   emojis-source/fluentui-emoji\n\
                Animated sources: emojis-source/fluentui-emoji-animated\n\
                Noto sources:     emojis-source/noto-emoji\n\
                Mapping files:    public/data\n\
                Stylesheets:      public/css\n\
                Debug target:     fluent\n\
                "
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum Target {
    Fluent,
    Noto,
}

impl Target {
    /// Return the mapping filename prefix for this emoji family.
    fn as_str(self) -> &'static str {
        match self {
            Self::Fluent => "fluent",
            Self::Noto => "noto",
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Print Unicode entries missing from the Discord-supported mapping.
    #[command(display_order = 4)]
    Debug {
        #[arg(long, short, value_name = "DIR", default_value = "public/data")]
        data: PathBuf,
        #[arg(long, value_enum, default_value = "fluent")]
        target: Target,
    },
    /// Stage 1: build Unicode-to-image mappings for Fluent and Noto.
    #[command(display_order = 1)]
    Data {
        #[arg(long, value_name = "FILE")]
        emoji_test: Option<PathBuf>,
        #[arg(
            long,
            value_name = "DIR",
            default_value = "emojis-source/fluentui-emoji"
        )]
        fluent: PathBuf,
        #[arg(
            long,
            value_name = "DIR",
            default_value = "emojis-source/fluentui-emoji-animated"
        )]
        animated: PathBuf,
        #[arg(long, value_name = "DIR", default_value = "emojis-source/noto-emoji")]
        noto: PathBuf,
        #[arg(long, short, value_name = "DIR", default_value = "public/data")]
        out: PathBuf,
    },
    /// Stage 2: intersect the mappings with the latest published Discord export.
    #[command(display_order = 2)]
    Discord {
        #[arg(long, value_name = "FILE")]
        export: Option<PathBuf>,
        #[arg(long, short, value_name = "DIR", default_value = "public/data")]
        data: PathBuf,
    },
    /// Stage 3: generate CSS from the Discord-supported mappings.
    #[command(display_order = 3)]
    Generate {
        #[arg(long, short, value_name = "DIR", default_value = "public/data")]
        data: PathBuf,
        #[arg(long, short, value_name = "DIR", default_value = "public/css")]
        out: PathBuf,
    },
}

/// Read a local text file when provided, or download the text from the URL.
fn input(path: Option<&Path>, url: &str) -> Result<String> {
    match path {
        Some(path) => Ok(fs::read_to_string(path)?),
        None => Ok(reqwest::blocking::Client::builder()
            .user_agent(concat!("discord-fluent/", env!("CARGO_PKG_VERSION")))
            .build()?
            .get(url)
            .send()?
            .error_for_status()?
            .text()?),
    }
}

/// Read and deserialize a mapping JSON file.
fn read_mapping(path: &Path) -> Result<data::Mapping> {
    let file = fs::File::open(path)?;
    Ok(serde_json::from_reader(file)?)
}

/// Write a mapping as formatted JSON and report its entry count.
fn write_mapping(path: &Path, mapping: &data::Mapping) -> Result<()> {
    let mut json = serde_json::to_vec_pretty(mapping)?;
    json.push(b'\n');
    fs::write(path, json)?;
    println!("{}: {} emojis", path.display(), mapping.emojis.len());
    Ok(())
}

/// Parse the CLI and execute the selected pipeline stage or debug command.
fn run() -> Result<()> {
    match Cli::parse().command {
        Commands::Debug { data, target } => {
            let target = target.as_str();
            let all = read_mapping(&data.join(format!("{target}.json")))?;
            let supported = read_mapping(&data.join(format!("{target}_discord.json")))?;
            if all.source != target || supported.source != target {
                return Err(format!("The mapping files must both have source '{target}'").into());
            }
            let supported_codes: HashSet<_> = supported
                .emojis
                .iter()
                .map(|emoji| &emoji.unicode)
                .collect();
            let mut count = 0;
            for emoji in &all.emojis {
                if !supported_codes.contains(&emoji.unicode) {
                    println!(
                        "{}\t{}\t{}\t{}",
                        emoji.glyph, emoji.unicode, emoji.status, emoji.name
                    );
                    count += 1;
                }
            }
            eprintln!("{count} Unicode entries missing from the Discord-supported mapping");
        }
        Commands::Data {
            emoji_test,
            fluent,
            animated,
            noto,
            out,
        } => {
            let unicode = input(emoji_test.as_deref(), UNICODE_URL)?;
            let (fluent, noto) = data::create_mappings(&unicode, &fluent, &animated, &noto)?;
            fs::create_dir_all(&out)?;
            write_mapping(&out.join("fluent.json"), &fluent)?;
            write_mapping(&out.join("noto.json"), &noto)?;
        }
        Commands::Discord { export, data } => {
            let export = input(export.as_deref(), DISCORD_URL)?;
            for target in ["fluent", "noto"] {
                let mapping = read_mapping(&data.join(format!("{target}.json")))?;
                let supported = discord::create_supported(&mapping, &export)?;
                write_mapping(&data.join(format!("{target}_discord.json")), &supported)?;
            }
        }
        Commands::Generate { data, out } => {
            let fluent = read_mapping(&data.join("fluent_discord.json"))?;
            let noto = read_mapping(&data.join("noto_discord.json"))?;
            fs::create_dir_all(&out)?;
            generate::generate(&fluent, &noto, &out)?;
        }
    }
    Ok(())
}

/// Report command errors and exit with a failure status.
fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}
