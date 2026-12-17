//! Command-line definition.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;

use crate::cinema::narrative::BranchPolicy;

/// Algorithmic music, cinema and scoring workstation.
///
/// Run without arguments to open the terminal UI. Every omitted creative
/// choice is randomized, and every run prints its seed so it can be
/// reproduced exactly.
#[derive(Debug, Parser)]
#[command(name = "generative-media-studio", version, about, long_about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Top-level commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Open the terminal workstation
    Tui(TuiArgs),
    /// Compose music and export it
    #[command(visible_alias = "a")]
    Audio(AudioArgs),
    /// Generate a story and render it
    #[command(visible_alias = "c")]
    Cinema(CinemaArgs),
    /// Make a voiced, animated show in a chosen style
    Show(ShowArgs),
    /// Produce a story together with a score that follows it
    #[command(visible_alias = "s", visible_alias = "produce")]
    Studio(StudioArgs),
    /// List the available feelings, themes, genres and more
    #[command(visible_alias = "ls")]
    List(ListArgs),
    /// Print a shell completion script
    Completions {
        /// Target shell
        shell: Shell,
    },
}

/// Which tab the terminal UI opens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum Tab {
    #[default]
    Studio,
    Audio,
    Cinema,
}

/// Options for `generative-media-studio tui`.
#[derive(Debug, Args)]
pub struct TuiArgs {
    /// Tab to open
    #[arg(long, value_enum, default_value_t = Tab::Studio)]
    pub tab: Tab,
}

/// Options for `generative-media-studio audio`.
#[derive(Debug, Args)]
pub struct AudioArgs {
    /// Emotional feeling (randomized if omitted)
    #[arg(short = 'm', long, visible_alias = "mood")]
    pub feeling: Option<String>,
    /// Game, film or genre theme (randomized if omitted)
    #[arg(short, long)]
    pub theme: Option<String>,
    /// Cultural or regional style (randomized if omitted)
    #[arg(short, long)]
    pub region: Option<String>,
    /// Comma-separated parts: vocals,drums,beats,bass,synths,lead,orchestral,cinematic
    #[arg(short, long)]
    pub instruments: Option<String>,
    /// Target length in seconds
    #[arg(short, long, default_value_t = 24.0)]
    pub duration: f64,
    /// Tempo in BPM (randomized if omitted)
    #[arg(short, long)]
    pub bpm: Option<f64>,
    /// Master volume multiplier, 0.0 to 2.0
    #[arg(short = 'v', long, default_value_t = 1.0)]
    pub volume: f64,
    /// Quality tier (see `generative-media-studio list qualities`)
    #[arg(short, long, default_value = "ultra")]
    pub quality: String,
    /// Export format: wav, aiff, au, raw, or mp3/ogg/flac via ffmpeg
    #[arg(short, long = "format", default_value = "wav")]
    pub format: String,
    /// Output path (extension follows --format)
    #[arg(short, long, default_value = "studio_score.wav")]
    pub out: PathBuf,
    /// Render and report without writing audio files
    #[arg(long)]
    pub no_export: bool,
    /// Random seed for reproducible results
    #[arg(short, long)]
    pub seed: Option<u64>,
    /// Randomize every musical parameter
    #[arg(long)]
    pub rand: bool,
    /// Also export one file per active part
    #[arg(long)]
    pub stems: bool,
    /// Print the generated lyrics
    #[arg(long)]
    pub lyrics: bool,
    /// Play the result through the system audio player
    #[arg(long)]
    pub play: bool,
}

/// Options for `generative-media-studio show`.
#[derive(Debug, Args)]
pub struct ShowArgs {
    /// Show style (random if omitted); see `list shows`
    #[arg(short = 's', long)]
    pub style: Option<String>,
    /// Length: scene, short, episode or movie
    #[arg(short, long, default_value = "short")]
    pub length: String,
    /// Episode number
    #[arg(short, long, default_value_t = 1)]
    pub episode: u32,
    /// Random seed for reproducible results
    #[arg(long)]
    pub seed: Option<u64>,
    /// Render quality: draft, standard, cinema or ultra
    #[arg(short, long, default_value = "draft")]
    pub quality: String,
    /// Output: mp4, gif, wav, script, json or sheet
    #[arg(short, long = "format", default_value = "mp4")]
    pub format: String,
    /// Output path (extension follows --format)
    #[arg(short, long, default_value = "show.mp4")]
    pub out: PathBuf,
    /// Leave subtitles off the picture
    #[arg(long)]
    pub no_subtitles: bool,
    /// Print the screenplay instead of writing a file
    #[arg(long)]
    pub print_script: bool,
}

/// Options for `generative-media-studio cinema`.
#[derive(Debug, Args)]
pub struct CinemaArgs {
    /// Format: scene, cutscene, show, season, movie (randomized if omitted)
    #[arg(short = 'm', long)]
    pub mode: Option<String>,
    /// Story genre (randomized if omitted)
    #[arg(short, long)]
    pub genre: Option<String>,
    /// Emotional tone (randomized if omitted)
    #[arg(short, long)]
    pub tone: Option<String>,
    /// Dramatic beats per episode
    #[arg(short, long)]
    pub beats: Option<usize>,
    /// Number of episodes
    #[arg(short, long)]
    pub episodes: Option<usize>,
    /// How forks are resolved
    #[arg(long, value_enum, default_value_t = BranchPolicy::Balanced)]
    pub branch_policy: BranchPolicy,
    /// Force a fork choice: NODE=CHOICE, where CHOICE is 1-3, A-C or a stance
    #[arg(long = "choice", value_name = "NODE=CHOICE", value_parser = parse_choice)]
    pub choices: Vec<(String, usize)>,
    /// Continue a series from a saved continuity file
    #[arg(long)]
    pub load_continuity: Option<PathBuf>,
    /// Save the resulting continuity for a later episode
    #[arg(long)]
    pub save_continuity: Option<PathBuf>,
    /// Render quality (see `generative-media-studio list video-qualities`)
    #[arg(short, long, default_value = "standard")]
    pub quality: String,
    /// Export format: gif, mp4, png, md, json
    #[arg(short, long = "format", default_value = "gif")]
    pub format: String,
    /// Output path (extension follows --format)
    #[arg(short, long, default_value = "studio_scene.gif")]
    pub out: PathBuf,
    /// Random seed for reproducible results
    #[arg(short, long)]
    pub seed: Option<u64>,
    /// Disable the HUD, fork badges and subtitles
    #[arg(long)]
    pub no_overlays: bool,
    /// Print the screenplay to the terminal
    #[arg(long)]
    pub print_script: bool,
}

/// Options for `generative-media-studio studio`.
#[derive(Debug, Args)]
pub struct StudioArgs {
    /// Replay a production from a manifest written by an earlier run
    #[arg(long, value_name = "FILE", conflicts_with_all = ["mode", "genre", "tone", "beats", "episodes", "seed"])]
    pub replay: Option<PathBuf>,
    /// Format: scene, cutscene, show, season, movie (randomized if omitted)
    #[arg(short = 'm', long)]
    pub mode: Option<String>,
    /// Story genre (randomized if omitted)
    #[arg(short, long)]
    pub genre: Option<String>,
    /// Emotional tone (randomized if omitted)
    #[arg(short, long)]
    pub tone: Option<String>,
    /// Dramatic beats per episode
    #[arg(short, long)]
    pub beats: Option<usize>,
    /// Number of episodes
    #[arg(short, long)]
    pub episodes: Option<usize>,
    /// How forks are resolved
    #[arg(long, value_enum, default_value_t = BranchPolicy::Balanced)]
    pub branch_policy: BranchPolicy,
    /// Force a fork choice: NODE=CHOICE, where CHOICE is 1-3, A-C or a stance
    #[arg(long = "choice", value_name = "NODE=CHOICE", value_parser = parse_choice)]
    pub choices: Vec<(String, usize)>,
    /// Continue a series from a saved continuity file
    #[arg(long)]
    pub load_continuity: Option<PathBuf>,
    /// Save the resulting continuity for a later episode
    #[arg(long)]
    pub save_continuity: Option<PathBuf>,
    /// Override the feeling the story would imply
    #[arg(long)]
    pub feeling: Option<String>,
    /// Override the musical theme the story would imply
    #[arg(long)]
    pub theme: Option<String>,
    /// Override the regional style
    #[arg(long)]
    pub region: Option<String>,
    /// Comma-separated parts: vocals,drums,beats,synths,orchestral,cinematic
    #[arg(short, long)]
    pub instruments: Option<String>,
    /// Tempo in BPM (defaults to the feeling's range)
    #[arg(long)]
    pub bpm: Option<f64>,
    /// Master volume multiplier, 0.0 to 2.0
    #[arg(short = 'v', long, default_value_t = 1.0)]
    pub volume: f64,
    /// Audio quality tier
    #[arg(long, default_value = "studio")]
    pub audio_quality: String,
    /// Video render quality
    #[arg(short, long, default_value = "standard")]
    pub quality: String,
    /// Which files to write: any of video,audio,script,manifest,stems
    #[arg(
        long,
        value_delimiter = ',',
        default_value = "video,audio,script,manifest"
    )]
    pub emit: Vec<Emit>,
    /// Output base path; extensions are added per file
    #[arg(short, long, default_value = "studio_production")]
    pub out: PathBuf,
    /// Random seed for reproducible results
    #[arg(short, long)]
    pub seed: Option<u64>,
    /// Disable the HUD, fork badges and subtitles
    #[arg(long)]
    pub no_overlays: bool,
    /// Print the screenplay to the terminal
    #[arg(long)]
    pub print_script: bool,
}

/// A kind of output a production can write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Emit {
    Video,
    Audio,
    Script,
    Manifest,
    Stems,
}

/// What `generative-media-studio list` can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Catalog {
    Feelings,
    Themes,
    Regions,
    Scales,
    Grooves,
    Qualities,
    Instruments,
    Formats,
    Genres,
    Tones,
    Palettes,
    VideoQualities,
}

/// Options for `generative-media-studio list`.
#[derive(Debug, Args)]
pub struct ListArgs {
    /// Which table to show
    #[arg(value_enum)]
    pub what: Catalog,
    /// Only entries whose name or description contains this text
    #[arg(short, long)]
    pub filter: Option<String>,
    /// Machine-readable output
    #[arg(long)]
    pub json: bool,
}

/// Parses `NODE=CHOICE` where choice is 1-3, A-C or a stance name.
pub fn parse_choice(raw: &str) -> Result<(String, usize), String> {
    let (node, choice) = raw
        .split_once('=')
        .ok_or_else(|| format!("expected NODE=CHOICE, got '{raw}'"))?;
    let index = match choice.trim().to_ascii_lowercase().as_str() {
        "1" | "a" | "ruthless" => 0,
        "2" | "b" | "diplomatic" => 1,
        "3" | "c" | "deceptive" => 2,
        other => {
            return Err(format!(
                "choice must be 1-3, A-C, ruthless, diplomatic or deceptive, got '{other}'"
            ));
        }
    };
    Ok((node.trim().to_string(), index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn definition_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn choices_parse_every_spelling() {
        assert_eq!(parse_choice("EP1_B3=ruthless"), Ok(("EP1_B3".into(), 0)));
        assert_eq!(parse_choice("EP1_B3=B"), Ok(("EP1_B3".into(), 1)));
        assert_eq!(parse_choice("x=3"), Ok(("x".into(), 2)));
        assert!(parse_choice("nonsense").is_err());
        assert!(parse_choice("x=9").is_err());
    }

    #[test]
    fn audio_defaults_match_the_prototype() {
        let cli = Cli::try_parse_from(["generative-media-studio", "audio"]).expect("parse");
        let Some(Command::Audio(args)) = cli.command else {
            panic!("expected audio")
        };
        assert_eq!(args.duration, 24.0);
        assert_eq!(args.quality, "ultra");
        assert_eq!(args.format, "wav");
    }
}
