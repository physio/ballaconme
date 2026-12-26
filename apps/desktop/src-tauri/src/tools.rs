//! Where the external tools the engine runs are: yt-dlp, ffmpeg and ffprobe.
//!
//! The Windows installer ships them in the `tools` folder next to the app's executable. They
//! are looked up, in this order:
//! 1. the `tools` folder next to the app's executable, where the installer puts them, then the
//!    folder of the executable itself;
//! 2. the folders of the `PATH`;
//! 3. winget's links folder (`%LOCALAPPDATA%\Microsoft\WinGet\Links`), which is on the `PATH`
//!    only in shells started after the install;
//! 4. winget's packages folder (`%LOCALAPPDATA%\Microsoft\WinGet\Packages`), inside the folders
//!    of the packages known to ship the tool, a few levels deep;
//! 5. Scoop's shims (`%USERPROFILE%\scoop\shims`) and Chocolatey's `bin` folder
//!    (`%ProgramData%\chocolatey\bin`).
//!
//! ffprobe is looked up next to ffmpeg first, so that the two come from the same build. A tool
//! that is not found is run by its bare name, which fails with `toolMissing`. The tools are
//! looked up again for every preparation, so installing one does not need a restart.
//!
//! yt-dlp may also have been updated into the user's own folder: see [`media::YtDlpUpdater`]
//! and [`SHIPPED_YT_DLP_VERSION`].

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// How many folder levels inside a winget package folder are searched.
const PACKAGE_DEPTH: usize = 3;

/// The folder next to the app's executable where the installer puts the tools.
pub const SHIPPED_TOOLS_FOLDER: &str = "tools";

/// The version of the yt-dlp the installer ships, as pinned in `packaging/bundle-inputs.json`.
/// An updated copy of yt-dlp is run instead only when it is newer.
pub const SHIPPED_YT_DLP_VERSION: &str = "2026.12.12";

/// An external tool the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// Downloads reference videos.
    YtDlp,
    /// Decodes reference videos, and merges picture and sound for yt-dlp.
    Ffmpeg,
    /// Reads the duration and frame rate of reference videos.
    Ffprobe,
}

impl Tool {
    /// The tool's name, without the executable extension.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "ffmpeg",
            Self::Ffprobe => "ffprobe",
        }
    }

    /// The tool's executable file name on this operating system.
    #[must_use]
    pub fn file_name(self) -> String {
        format!("{}{}", self.name(), env::consts::EXE_SUFFIX)
    }

    /// The prefixes of the winget package folders that ship the tool.
    const fn winget_packages(self) -> &'static [&'static str] {
        match self {
            Self::YtDlp => &["yt-dlp.yt-dlp_"],
            Self::Ffmpeg | Self::Ffprobe => &["Gyan.FFmpeg", "yt-dlp.FFmpeg_", "BtbN.FFmpeg"],
        }
    }
}

/// The places of the environment where tools may be installed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolEnvironment {
    /// The folder of the app's executable.
    pub executable_folder: Option<PathBuf>,
    /// The `PATH` variable.
    pub path: Option<OsString>,
    /// The `LOCALAPPDATA` folder.
    pub local_app_data: Option<PathBuf>,
    /// The `USERPROFILE` folder.
    pub user_profile: Option<PathBuf>,
    /// The `ProgramData` folder.
    pub program_data: Option<PathBuf>,
}

impl ToolEnvironment {
    /// The environment of this process.
    #[must_use]
    pub fn of_this_process() -> Self {
        Self {
            executable_folder: env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_path_buf)),
            path: env::var_os("PATH"),
            local_app_data: env::var_os("LOCALAPPDATA").map(PathBuf::from),
            user_profile: env::var_os("USERPROFILE").map(PathBuf::from),
            program_data: env::var_os("ProgramData").map(PathBuf::from),
        }
    }
}

/// The tools to run: found paths, or bare names when not found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    /// The yt-dlp executable.
    pub yt_dlp: PathBuf,
    /// The ffmpeg executable.
    pub ffmpeg: PathBuf,
    /// The ffprobe executable.
    pub ffprobe: PathBuf,
    /// Whether ffmpeg was found, so that yt-dlp can be told where it is.
    pub ffmpeg_found: bool,
    /// Whether yt-dlp is the copy the installer ships, of [`SHIPPED_YT_DLP_VERSION`].
    pub yt_dlp_shipped: bool,
}

/// Looks the tools up in an environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSearch {
    environment: ToolEnvironment,
}

impl ToolSearch {
    /// A search in `environment`.
    #[must_use]
    pub const fn new(environment: ToolEnvironment) -> Self {
        Self { environment }
    }

    /// A search in the environment of this process.
    #[must_use]
    pub fn of_this_process() -> Self {
        Self::new(ToolEnvironment::of_this_process())
    }

    /// Finds every tool. A tool that is not found gets its bare name.
    #[must_use]
    pub fn locate(&self) -> Tools {
        let ffmpeg = self.find(Tool::Ffmpeg);
        let next_to_ffmpeg = ffmpeg
            .as_deref()
            .and_then(Path::parent)
            .map(|folder| folder.join(Tool::Ffprobe.file_name()))
            .filter(|path| path.is_file());
        let ffprobe = next_to_ffmpeg.or_else(|| self.find(Tool::Ffprobe));
        let bare = |tool: Tool| PathBuf::from(tool.name());
        let yt_dlp = self.find(Tool::YtDlp);
        let shipped_folder = self.shipped_folder();
        Tools {
            yt_dlp_shipped: yt_dlp
                .as_deref()
                .and_then(Path::parent)
                .zip(shipped_folder.as_deref())
                .is_some_and(|(found, shipped)| found == shipped),
            yt_dlp: yt_dlp.unwrap_or_else(|| bare(Tool::YtDlp)),
            ffmpeg_found: ffmpeg.is_some(),
            ffmpeg: ffmpeg.unwrap_or_else(|| bare(Tool::Ffmpeg)),
            ffprobe: ffprobe.unwrap_or_else(|| bare(Tool::Ffprobe)),
        }
    }

    /// The folder where the installer puts the tools, next to the app's executable.
    fn shipped_folder(&self) -> Option<PathBuf> {
        self.environment
            .executable_folder
            .as_ref()
            .map(|folder| folder.join(SHIPPED_TOOLS_FOLDER))
    }

    /// The path of `tool`, or `None` when it is in none of the places searched.
    #[must_use]
    pub fn find(&self, tool: Tool) -> Option<PathBuf> {
        let file_name = tool.file_name();
        let in_folder = |folder: &Path| Some(folder.join(&file_name)).filter(|path| path.is_file());
        let environment = &self.environment;
        let winget = environment
            .local_app_data
            .as_ref()
            .map(|folder| folder.join("Microsoft").join("WinGet"));

        let mut folders: Vec<PathBuf> = self.shipped_folder().into_iter().collect();
        folders.extend(environment.executable_folder.iter().cloned());
        if let Some(path) = &environment.path {
            folders.extend(env::split_paths(path).filter(|folder| !folder.as_os_str().is_empty()));
        }
        folders.extend(winget.iter().map(|winget| winget.join("Links")));
        if let Some(found) = folders.iter().find_map(|folder| in_folder(folder)) {
            return Some(found);
        }
        if let Some(found) = winget
            .as_ref()
            .and_then(|winget| find_in_packages(&winget.join("Packages"), tool, &file_name))
        {
            return Some(found);
        }
        let others = [
            environment
                .user_profile
                .as_ref()
                .map(|folder| folder.join("scoop").join("shims")),
            environment
                .program_data
                .as_ref()
                .map(|folder| folder.join("chocolatey").join("bin")),
        ];
        others.iter().flatten().find_map(|folder| in_folder(folder))
    }
}

/// `file_name` inside the winget package folders of `tool` under `packages`, searched a few
/// levels deep, in name order.
fn find_in_packages(packages: &Path, tool: Tool, file_name: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = fs::read_dir(packages)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_name().to_str().is_some_and(|name| {
                tool.winget_packages()
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
            })
        })
        .map(|entry| entry.path())
        .collect();
    candidates.sort();
    candidates
        .iter()
        .find_map(|package| find_below(package, file_name, PACKAGE_DEPTH))
}

/// `file_name` in `folder` or in its subfolders down to `depth` levels, in name order.
fn find_below(folder: &Path, file_name: &str, depth: usize) -> Option<PathBuf> {
    let file = folder.join(file_name);
    if file.is_file() {
        return Some(file);
    }
    if depth == 0 {
        return None;
    }
    let mut subfolders: Vec<PathBuf> = fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    subfolders.sort();
    subfolders
        .iter()
        .find_map(|subfolder| find_below(subfolder, file_name, depth - 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempFolder;

    /// Creates an empty file at `relative` under `root`, and its folders.
    fn touch(root: &Path, relative: &str) -> PathBuf {
        let file = root.join(relative);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"").unwrap();
        file
    }

    fn exe(tool: Tool) -> String {
        tool.file_name()
    }

    fn search(environment: ToolEnvironment) -> ToolSearch {
        ToolSearch::new(environment)
    }

    #[test]
    fn names_each_tool_with_the_executable_extension_of_the_system() {
        assert_eq!(Tool::YtDlp.name(), "yt-dlp");
        assert_eq!(Tool::Ffmpeg.name(), "ffmpeg");
        assert_eq!(Tool::Ffprobe.name(), "ffprobe");
        assert_eq!(
            Tool::Ffmpeg.file_name(),
            format!("ffmpeg{}", env::consts::EXE_SUFFIX)
        );
    }

    #[test]
    fn finds_a_tool_on_the_path() {
        let root = TempFolder::new();
        let empty = root.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        let tools = root.path().join("tools");
        let yt_dlp = touch(&tools, &exe(Tool::YtDlp));
        let path = env::join_paths([empty, tools]).unwrap();
        let found = search(ToolEnvironment {
            path: Some(path),
            ..ToolEnvironment::default()
        })
        .find(Tool::YtDlp);
        assert_eq!(found, Some(yt_dlp));
    }

    #[test]
    fn prefers_the_folder_of_the_app_to_the_path() {
        let root = TempFolder::new();
        let bundled = touch(&root.path().join("app"), &exe(Tool::Ffmpeg));
        touch(&root.path().join("path"), &exe(Tool::Ffmpeg));
        let found = search(ToolEnvironment {
            executable_folder: Some(root.path().join("app")),
            path: Some(root.path().join("path").into_os_string()),
            ..ToolEnvironment::default()
        })
        .find(Tool::Ffmpeg);
        assert_eq!(found, Some(bundled));
    }

    #[test]
    fn prefers_the_tools_the_installer_ships_and_knows_their_yt_dlp() {
        let root = TempFolder::new();
        let app = root.path().join("app");
        let shipped = app.join(SHIPPED_TOOLS_FOLDER);
        let yt_dlp = touch(&shipped, &exe(Tool::YtDlp));
        let ffmpeg = touch(&shipped, &exe(Tool::Ffmpeg));
        let ffprobe = touch(&shipped, &exe(Tool::Ffprobe));
        touch(&app, &exe(Tool::Ffmpeg));
        touch(&root.path().join("path"), &exe(Tool::YtDlp));
        let tools = search(ToolEnvironment {
            executable_folder: Some(app),
            path: Some(root.path().join("path").into_os_string()),
            ..ToolEnvironment::default()
        })
        .locate();
        assert_eq!(
            tools,
            Tools {
                yt_dlp,
                ffmpeg,
                ffprobe,
                ffmpeg_found: true,
                yt_dlp_shipped: true,
            }
        );
    }

    #[test]
    fn does_not_take_a_yt_dlp_found_elsewhere_for_the_shipped_one() {
        let root = TempFolder::new();
        let app = root.path().join("app");
        touch(&app.join(SHIPPED_TOOLS_FOLDER), &exe(Tool::Ffmpeg));
        let yt_dlp = touch(&app, &exe(Tool::YtDlp));
        let tools = search(ToolEnvironment {
            executable_folder: Some(app),
            ..ToolEnvironment::default()
        })
        .locate();
        assert_eq!(tools.yt_dlp, yt_dlp);
        assert!(!tools.yt_dlp_shipped);
    }

    #[test]
    fn pins_the_shipped_yt_dlp_version_of_the_bundle_inputs() {
        let inputs: serde_json::Value =
            serde_json::from_str(include_str!("../../../../packaging/bundle-inputs.json")).unwrap();
        assert_eq!(inputs["ytDlp"]["version"], SHIPPED_YT_DLP_VERSION);
        assert!(
            SHIPPED_YT_DLP_VERSION
                .parse::<media::YtDlpVersion>()
                .is_ok()
        );
    }

    #[test]
    fn finds_a_tool_in_winget_links_off_the_path() {
        let root = TempFolder::new();
        let link = touch(
            root.path(),
            &format!("Microsoft/WinGet/Links/{}", exe(Tool::YtDlp)),
        );
        let found = search(ToolEnvironment {
            local_app_data: Some(root.path().to_path_buf()),
            ..ToolEnvironment::default()
        })
        .find(Tool::YtDlp);
        assert_eq!(found, Some(link));
    }

    #[test]
    fn finds_tools_deep_inside_their_winget_packages() {
        let root = TempFolder::new();
        let packages = "Microsoft/WinGet/Packages";
        let yt_dlp = touch(
            root.path(),
            &format!(
                "{packages}/yt-dlp.yt-dlp_Microsoft.Winget.Source_8wekyb3d8bbwe/{}",
                exe(Tool::YtDlp)
            ),
        );
        let ffmpeg = touch(
            root.path(),
            &format!(
                "{packages}/Gyan.FFmpeg_Microsoft.Winget.Source_8wekyb3d8bbwe/ffmpeg-9.1-full_build/bin/{}",
                exe(Tool::Ffmpeg)
            ),
        );
        let ffprobe = touch(
            root.path(),
            &format!(
                "{packages}/Gyan.FFmpeg_Microsoft.Winget.Source_8wekyb3d8bbwe/ffmpeg-9.1-full_build/bin/{}",
                exe(Tool::Ffprobe)
            ),
        );
        let tools = search(ToolEnvironment {
            local_app_data: Some(root.path().to_path_buf()),
            ..ToolEnvironment::default()
        })
        .locate();
        assert_eq!(
            tools,
            Tools {
                yt_dlp,
                ffmpeg,
                ffprobe,
                ffmpeg_found: true,
                yt_dlp_shipped: false,
            }
        );
    }

    #[test]
    fn ignores_tools_of_unrelated_packages_and_beyond_the_search_depth() {
        let root = TempFolder::new();
        let packages = "Microsoft/WinGet/Packages";
        touch(
            root.path(),
            &format!("{packages}/Other.Tool_x/{}", exe(Tool::Ffmpeg)),
        );
        touch(
            root.path(),
            &format!("{packages}/Gyan.FFmpeg_x/a/b/c/d/{}", exe(Tool::Ffmpeg)),
        );
        let found = search(ToolEnvironment {
            local_app_data: Some(root.path().to_path_buf()),
            ..ToolEnvironment::default()
        })
        .find(Tool::Ffmpeg);
        assert_eq!(found, None);
    }

    #[test]
    fn finds_tools_installed_with_scoop_or_chocolatey() {
        let root = TempFolder::new();
        let scoop = touch(
            root.path(),
            &format!("user/scoop/shims/{}", exe(Tool::YtDlp)),
        );
        let chocolatey = touch(
            root.path(),
            &format!("data/chocolatey/bin/{}", exe(Tool::Ffmpeg)),
        );
        let search = search(ToolEnvironment {
            user_profile: Some(root.path().join("user")),
            program_data: Some(root.path().join("data")),
            ..ToolEnvironment::default()
        });
        assert_eq!(search.find(Tool::YtDlp), Some(scoop));
        assert_eq!(search.find(Tool::Ffmpeg), Some(chocolatey));
    }

    #[test]
    fn takes_ffprobe_from_the_folder_of_ffmpeg_first() {
        let root = TempFolder::new();
        let ffmpeg = touch(&root.path().join("first"), &exe(Tool::Ffmpeg));
        touch(&root.path().join("first"), &exe(Tool::Ffprobe));
        touch(&root.path().join("second"), &exe(Tool::Ffprobe));
        let path =
            env::join_paths([root.path().join("second"), root.path().join("first")]).unwrap();
        let tools = search(ToolEnvironment {
            path: Some(path),
            ..ToolEnvironment::default()
        })
        .locate();
        assert_eq!(tools.ffmpeg, ffmpeg);
        assert_eq!(
            tools.ffprobe,
            root.path().join("first").join(exe(Tool::Ffprobe))
        );
    }

    #[test]
    fn runs_missing_tools_by_their_bare_names() {
        let root = TempFolder::new();
        let tools = search(ToolEnvironment {
            executable_folder: Some(root.path().to_path_buf()),
            path: Some(OsString::new()),
            local_app_data: Some(root.path().join("missing")),
            ..ToolEnvironment::default()
        })
        .locate();
        assert_eq!(
            tools,
            Tools {
                yt_dlp: PathBuf::from("yt-dlp"),
                ffmpeg: PathBuf::from("ffmpeg"),
                ffprobe: PathBuf::from("ffprobe"),
                ffmpeg_found: false,
                yt_dlp_shipped: false,
            }
        );
    }

    #[test]
    fn finds_nothing_in_an_empty_environment() {
        let search = search(ToolEnvironment::default());
        for tool in [Tool::YtDlp, Tool::Ffmpeg, Tool::Ffprobe] {
            assert_eq!(search.find(tool), None);
        }
    }

    #[test]
    fn does_not_take_a_folder_named_like_the_tool_for_the_tool() {
        let root = TempFolder::new();
        fs::create_dir_all(root.path().join(exe(Tool::YtDlp))).unwrap();
        let found = search(ToolEnvironment {
            executable_folder: Some(root.path().to_path_buf()),
            ..ToolEnvironment::default()
        })
        .find(Tool::YtDlp);
        assert_eq!(found, None);
    }
}
