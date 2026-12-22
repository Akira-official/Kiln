//! Getting each kind of server onto the disk, ready to start.
use crate::{
    catalog::{From, Kind},
    sources::{check_version, download, ensure_java, java_exe, json, page, text, unzip, Sum},
    store::Launch,
    Res, Say,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const FILL: &str = "https://fill.papermc.io/v3/projects";
const LEAVES: &str = "https://api.leavesmc.org/v2/projects/leaves";
const MOHIST: &str = "https://api.mohistmc.com/project";
const PUFFER: &str = "https://ci.pufferfish.host/job";
const SPONGE: &str = "https://dl-api.spongepowered.org/v2/groups/org.spongepowered/artifacts/spongevanilla/versions";
const FORGE: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const NEO: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";
const NUKKIT: &str = "https://repo.opencollab.dev/api/maven/latest";
const ARCLIGHT: &str = "https://api.github.com/repos/IzzelAliz/Arclight/releases?per_page=60";
const LEAF: &str = "https://api.github.com/repos/Winds-Studio/Leaf/releases?per_page=60";
const POCKET: &str = "https://api.github.com/repos/pmmp/PocketMine-MP/releases?per_page=30";
const BUNGEE: &str = "https://ci.md-5.net/job/BungeeCord/lastSuccessfulBuild/artifact/bootstrap/target/BungeeCord.jar";
const BUILDTOOLS: &str = "https://hub.spigotmc.org/jenkins/job/BuildTools/lastSuccessfulBuild/artifact/target/BuildTools.jar";

pub struct Installed {
    pub launch: Launch,
    pub java: u32,
    pub early_build: bool,
    /// The Minecraft version, when the picked version is only a family such as 1.21.
    pub exact: Option<String>,
    /// The loader or build that was picked, for show.
    pub build: String,
}

/// What an install tells the screen: a stage with a percentage, or a line of an installer's output.
pub type Step<'a> = &'a dyn Fn(&str, u64, u64, &str);

fn is_release(v: &str) -> bool { v.contains('.') && v.chars().all(|c| c.is_ascii_digit() || c == '.') }
fn arr(v: &Value) -> impl DoubleEndedIterator<Item = &Value> { v.as_array().into_iter().flatten() }
fn strs<'a>(v: &'a Value, key: &'a str) -> impl Iterator<Item = String> + 'a { arr(v).filter_map(move |x| x[key].as_str()).map(String::from) }

/// 1.21.9 < 1.21.10 < 26.1
pub fn order(v: &str) -> Vec<u32> { v.split(['.', '-']).map(|p| p.parse().unwrap_or(0)).collect() }
fn newest_first(mut v: Vec<String>) -> Vec<String> { v.sort_by_key(|x| std::cmp::Reverse(order(x))); v.dedup(); v }

/// NeoForge 21.1.200 is for Minecraft 1.21.1; 26.4.1.5 is for 26.4.1.
fn neo_minecraft(v: &str) -> Option<String> {
    let n: Vec<u32> = v.split('-').next()?.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let three = |a: u32, b: u32, c: u32| if c == 0 { format!("{a}.{b}") } else { format!("{a}.{b}.{c}") };
    match n[..] { [a, b, _] if a >= 20 => Some(three(1, a, b)), [a, b, c, _] => Some(three(a, b, c)), _ => None }
}
fn neo_versions() -> Res<Vec<String>> {
    Ok(arr(&json("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge", &[])?["versions"])
        .filter_map(|x| x.as_str()).filter(|v| neo_minecraft(v).is_some()).map(String::from).collect())
}
fn forge_builds() -> Res<Vec<(String, String)>> {
    Ok(page(&format!("{FORGE}/maven-metadata.xml"))?.split("<version>").skip(1).filter_map(|x| x.split("</version>").next())
        .filter_map(|v| v.split_once('-').map(|(mc, _)| (mc.to_string(), v.to_string()))).collect())
}
/// "arclight-neoforge-1.21.1-1.0.1-8ec9529.jar" to its Minecraft version.
fn arclight_minecraft<'a>(file: &'a str, loader: &str) -> Option<&'a str> { file.strip_prefix(&format!("arclight-{loader}-"))?.split('-').next() }

/// Versions to choose from, newest first.
pub fn versions(kind: Kind) -> Res<Vec<String>> {
    let list: Vec<String> = match kind.egg().from {
        From::Mojang { snapshots } => {
            let m = json(MANIFEST, &[])?;
            // Mojang publishes no server download before 1.2.5.
            let mut v: Vec<String> = arr(&m["versions"]).filter(|x| x["type"] == if snapshots { "snapshot" } else { "release" }).filter_map(|x| x["id"].as_str()).filter(|v| check_version(v).is_ok()).map(String::from).collect();
            if let Some(i) = v.iter().position(|x| x == "1.2.5") { v.truncate(i + 1) }
            if snapshots { v.truncate(120) }
            v
        }
        From::Fill(p) => {
            let all: Vec<String> = json(&format!("{FILL}/{p}"), &[])?["versions"].as_object().into_iter().flat_map(|o| o.values())
                .flat_map(|v| arr(v).filter_map(|x| x.as_str()).map(String::from).collect::<Vec<_>>()).collect();
            let done: Vec<String> = all.iter().filter(|v| is_release(v)).cloned().collect();
            newest_first(if done.is_empty() { all } else { done })
        }
        From::Purpur => arr(&json("https://api.purpurmc.org/v2/purpur", &[])?["versions"]).rev().filter_map(|x| x.as_str()).map(String::from).collect(),
        From::Leaves => newest_first(arr(&json(LEAVES, &[])?["versions"]).filter_map(|x| x.as_str()).map(String::from).collect()),
        From::Leaf => newest_first(strs(&json(LEAF, &[])?, "tag_name").filter_map(|t| t.strip_prefix("ver-").map(String::from)).filter(|v| is_release(v)).collect()),
        From::Pufferfish => newest_first(strs(&json("https://ci.pufferfish.host/api/json", &[])?["jobs"], "name")
            .filter_map(|n| n.strip_prefix("Pufferfish-").map(String::from)).filter(|v| is_release(v)).collect()),
        From::BuildTools(_) => newest_first(page("https://hub.spigotmc.org/versions/")?.split("href=\"").skip(1)
            .filter_map(|x| x.split(".json\"").next()).filter(|v| is_release(v)).map(String::from).collect()),
        From::Fabric => arr(&json("https://meta.fabricmc.net/v2/versions/game", &[])?).filter(|x| x["stable"] == true).filter_map(|x| x["version"].as_str()).map(String::from).collect(),
        From::Quilt => arr(&json("https://meta.quiltmc.org/v3/versions/game", &[])?).filter(|x| x["stable"] == true).filter_map(|x| x["version"].as_str()).map(String::from).collect(),
        // Forge's installer can set up servers by itself from 1.5.2 on.
        From::Forge => newest_first(forge_builds()?.into_iter().map(|b| b.0).filter(|v| is_release(v) && order(v) >= vec![1, 5, 2]).collect()),
        From::NeoForge => newest_first(neo_versions()?.iter().filter_map(|v| neo_minecraft(v)).collect()),
        From::Mohist(p) => {
            // Their list also names versions that have no build yet, so ask about each one, all at once.
            let all: Vec<String> = strs(&json(&format!("{MOHIST}/{p}/versions"), &[])?, "name").collect();
            let has: Vec<bool> = std::thread::scope(|s| {
                let asks: Vec<_> = all.iter().map(|v| s.spawn(move || check_version(v).is_ok() && json(&format!("{MOHIST}/{p}/{v}/builds/latest"), &[]).is_ok_and(|b| b["id"].is_u64()))).collect();
                asks.into_iter().map(|a| a.join().unwrap_or(false)).collect()
            });
            newest_first(all.into_iter().zip(has).filter(|(_, h)| *h).map(|(v, _)| v).collect())
        }
        From::Arclight(l) => newest_first(arr(&json(ARCLIGHT, &[])?).flat_map(|r| strs(&r["assets"], "name").collect::<Vec<_>>())
            .filter_map(|f| arclight_minecraft(&f, l).map(String::from)).filter(|v| is_release(v)).collect()),
        From::Sponge => {
            let v = json(SPONGE, &[("recommended", "true"), ("limit", "25")])?;
            newest_first(v["artifacts"].as_object().into_iter().flat_map(|o| o.values()).filter_map(|a| a["tagValues"]["minecraft"].as_str()).map(String::from).collect())
        }
        From::GitHub { repo, file, .. } => arr(&json(&format!("https://api.github.com/repos/{repo}/releases?per_page=30"), &[])?)
            .filter(|r| r["prerelease"] == false && arr(&r["assets"]).any(|a| a["name"] == file)).filter_map(|r| r["tag_name"].as_str()).map(String::from).collect(),
        From::PocketMine => arr(&json(POCKET, &[])?).filter(|r| r["prerelease"] == false).filter_map(|r| r["tag_name"].as_str()).map(String::from).collect(),
        From::Bedrock { preview } => vec![bedrock(preview)?.1],
        From::Bungee | From::Geyser | From::Nukkit => vec!["latest".into()],
        From::Own => vec!["custom".into()],
    };
    if list.is_empty() { Err("The version list came back empty. Try again in a minute.".into()) } else { Ok(list) }
}

fn bedrock(preview: bool) -> Res<(String, String)> {
    let want = if preview { "serverBedrockPreviewWindows" } else { "serverBedrockWindows" };
    let v = json("https://net-secondary.web.minecraft-services.net/api/v1.0/download/links", &[])?;
    let url = arr(&v["result"]["links"]).find(|l| l["downloadType"] == want).map(|l| text(&l["downloadUrl"])).ok_or("Mojang does not list a Bedrock server right now.")??;
    if !url.starts_with("https://www.minecraft.net/") { return Err("Mojang's download address looks wrong, so Kiln did not use it.".into()) }
    let ver = url.rsplit('/').next().unwrap_or("").trim_start_matches("bedrock-server-").trim_end_matches(".zip").to_string();
    check_version(&ver)?;
    Ok((url, ver))
}

/// Mojang's own description of one version.
fn mojang(version: &str) -> Res<Value> {
    let m = json(MANIFEST, &[])?;
    let url = arr(&m["versions"]).find(|v| v["id"] == version).map(|v| text(&v["url"])).ok_or("Mojang does not list that version.")??;
    json(&url, &[])
}
/// Minecraft 1.7 to 1.16 came with a logging library that let strangers run code (CVE-2021-44228).
/// Mojang's fix for servers is a settings file; the address of each contains its fingerprint.
fn log4shell(version: &str, dir: &Path) -> Res<()> {
    let v = order(version);
    let file = if v < vec![1, 7] || v >= vec![1, 17] { return Ok(()) } else if v < vec![1, 12] { "dd2b723346a8dcd48e7f4d245f6bf09e98db9696/log4j2_17-111.xml" } else { "02937d122c86ce73319ef9975b58896fc1b491d1/log4j2_112-116.xml" };
    download(&format!("https://launcher.mojang.com/v1/objects/{file}"), &dir.join(LOG_FIX), Sum::Sha1(file[..40].into()), &|_, _| {})
}
pub const LOG_FIX: &str = "log4j2-safe.xml";

/// The Java a Minecraft version asks for. Kinds without one run on the newest long-term release.
fn java_for(version: &str) -> u32 { mojang(version).ok().and_then(|m| m["javaVersion"]["majorVersion"].as_u64()).unwrap_or(25) as u32 }

/// A GitHub release file, checked against the fingerprint GitHub keeps for it.
fn github_file(a: &Value, to: &Path, step: Step) -> Res<()> {
    let sum = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(|s| Sum::Sha256(s.into())).unwrap_or(Sum::None);
    download(&text(&a["browser_download_url"])?, to, sum, &|d, t| step("server", d, t, ""))
}

pub fn install(home: &Path, kind: Kind, version: &str, loader: Option<&str>, dir: &Path, step: Step) -> Res<Installed> {
    check_version(version)?;
    if let Some(l) = loader { check_version(l)? }
    let (to, got) = (dir.join("server.jar"), |d: u64, t: u64| step("server", d, t, ""));
    let done = |java: u32, early: bool, build: String| Ok(Installed { launch: Launch::Jar("server.jar".into()), java, early_build: early, exact: None, build });
    let java = |major: u32| ensure_java(home, major, &|d, t| step("java", d, t, ""));
    match kind.egg().from {
        From::Mojang { .. } => {
            let m = mojang(version)?;
            let s = &m["downloads"]["server"];
            if s.is_null() { return Err("Mojang has no server download for that version.".into()) }
            download(&text(&s["url"])?, &to, Sum::Sha1(text(&s["sha1"])?), &got)?;
            log4shell(version, dir)?;
            done(m["javaVersion"]["majorVersion"].as_u64().unwrap_or(8) as u32, false, String::new())
        }
        From::Fill(p) => {
            let about = json(&format!("{FILL}/{p}/versions/{version}"), &[])?;
            let b = json(&format!("{FILL}/{p}/versions/{version}/builds/latest"), &[])?;
            let d = &b["downloads"]["server:default"];
            download(&text(&d["url"])?, &to, Sum::Sha256(text(&d["checksums"]["sha256"])?), &got)?;
            // Older Minecraft breaks on newer Java, so Mojang's word goes first; proxies use the service's.
            let j = if kind.needs_eula() { java_for(version) } else { about["version"]["java"]["version"]["minimum"].as_u64().unwrap_or(21).max(17) as u32 };
            done(j, !matches!(b["channel"].as_str(), Some("STABLE" | "RECOMMENDED")), format!("build {}", b["id"]))
        }
        From::Purpur => {
            let base = format!("https://api.purpurmc.org/v2/purpur/{version}");
            let b = json(&format!("{base}/latest"), &[])?;
            let build = text(&b["build"])?;
            check_version(&build)?;
            download(&format!("{base}/{build}/download"), &to, Sum::Md5(text(&b["md5"])?), &got)?;
            done(java_for(version), b["metadata"]["type"] == "experimental", format!("build {build}"))
        }
        From::Leaves => {
            let b = json(&format!("{LEAVES}/versions/{version}/builds/latest"), &[])?;
            let (d, n) = (&b["downloads"]["application"], b["build"].as_u64().unwrap_or(0));
            let name = text(&d["name"])?;
            check_version(&name)?;
            download(&format!("{LEAVES}/versions/{version}/builds/{n}/downloads/{name}"), &to, Sum::Sha256(text(&d["sha256"])?), &got)?;
            done(java_for(version), b["channel"] == "experimental", format!("build {n}"))
        }
        From::Leaf => {
            let r = json(&format!("https://api.github.com/repos/Winds-Studio/Leaf/releases/tags/ver-{version}"), &[])?;
            let a = arr(&r["assets"]).find(|a| a["name"].as_str().is_some_and(|n| n.starts_with("leaf-") && n.ends_with(".jar"))).ok_or("Leaf has no download for that version.")?;
            github_file(a, &to, step)?;
            done(java_for(version), r["prerelease"] == true, a["name"].as_str().and_then(|n| n.trim_end_matches(".jar").rsplit('-').next()).map(|n| format!("build {n}")).unwrap_or_default())
        }
        From::Pufferfish => {
            let base = format!("{PUFFER}/Pufferfish-{version}/lastSuccessfulBuild");
            let b = json(&format!("{base}/api/json"), &[])?;
            let a = arr(&b["artifacts"]).find(|a| a["fileName"].as_str().is_some_and(|n| n.contains("paperclip") && n.ends_with(".jar"))).or_else(|| b["artifacts"].get(0)).ok_or("Pufferfish has no download for that version.")?;
            let path = text(&a["relativePath"])?;
            if path.contains("..") || path.contains([':', '?', '#', ' ']) { return Err("Pufferfish sent an unusable address.".into()) }
            download(&format!("{base}/artifact/{path}"), &to, Sum::None, &got)?;
            let exact = path.split('-').find(|p| is_release(p)).unwrap_or(version).to_string();
            Ok(Installed { exact: Some(exact.clone()), ..done(java_for(&exact), false, format!("{exact}, build {}", b["number"]))? })
        }
        From::BuildTools(what) => {
            // Compiled away from the server, in a folder whose path has no spaces to trip over.
            let j = java_for(version);
            java(j)?;
            let jdk = crate::sources::ensure_jdk(home, j, &|d, t| step("java", d, t, ""))?;
            let work = home.join("build");
            fs::create_dir_all(&work).say("Could not make the build folder")?;
            download(BUILDTOOLS, &work.join("BuildTools.jar"), Sum::None, &got)?;
            // It fetches a lot from one busy site and picks up where it left off, so one dropped connection is no reason to give up.
            let _ = fs::remove_dir_all(work.join("out"));
            let build = || run(&jdk, &["-jar", "BuildTools.jar", "--rev", version, "--compile", what, "--output-dir", "out"], &work, step);
            let r = build().or_else(|_| build()).or_else(|_| build());
            r.map_err(|e| format!("{what} could not be built. {e}"))?;
            // Building CraftBukkit or Spigot can leave both, so take the one that was asked for.
            let made = fs::read_dir(work.join("out")).into_iter().flatten().flatten().map(|f| f.path()).find(|p| p.extension().is_some_and(|x| x == "jar") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{what}-")))).ok_or(format!("{what} was built, but its file is missing."))?;
            fs::copy(made, &to).say("Could not copy the finished build")?;
            let _ = fs::remove_dir_all(work.join("out"));
            done(j, false, "built here".into())
        }
        From::Fabric => {
            let first = |what: &str| newest_stable(&json(&format!("https://meta.fabricmc.net/v2/versions/{what}"), &[])?);
            let l = match loader { Some(l) => l.to_string(), None => first("loader")? };
            // Fabric builds this file on request and publishes no checksum for it.
            download(&format!("https://meta.fabricmc.net/v2/versions/loader/{version}/{l}/{}/server/jar", first("installer")?), &to, Sum::None, &got)?;
            done(java_for(version), false, format!("loader {l}"))
        }
        From::Quilt => {
            let l = match loader { Some(l) => l.to_string(), None => arr(&json("https://meta.quiltmc.org/v3/versions/loader", &[])?).filter_map(|x| x["version"].as_str()).find(|v| is_release(v)).ok_or("Quilt's version list came back empty.")?.to_string() };
            let i = json("https://meta.quiltmc.org/v3/versions/installer", &[])?;
            let tool = dir.join("installer.jar");
            download(&text(&i[0]["url"])?, &tool, Sum::Sha256(text(&i[0]["hashes"]["sha256"])?), &got)?;
            let j = java_for(version);
            java(j)?;
            // The installer needs a recent Java even when the game does not.
            run(&java(j.max(21))?, &["-jar", "installer.jar", "install", "server", version, &l, "--install-dir=.", "--download-server"], dir, step)?;
            let _ = fs::remove_file(tool);
            if to.exists() { let _ = fs::rename(&to, dir.join("minecraft.jar")); let _ = fs::write(dir.join("quilt-server-launcher.properties"), "serverJar=minecraft.jar\n"); }
            Ok(Installed { launch: Launch::Jar("quilt-server-launch.jar".into()), java: j, early_build: false, exact: None, build: format!("loader {l}") })
        }
        From::Forge => {
            let full = match loader {
                Some(l) => format!("{version}-{l}"),
                None => forge_builds()?.into_iter().filter(|b| b.0 == version).max_by_key(|b| order(&b.1)).ok_or("Forge has no build for that version.")?.1,
            };
            let url = format!("{FORGE}/{full}/forge-{full}-installer.jar");
            loader_installer(home, version, dir, &url, Sum::Sha1(page(&format!("{url}.sha1"))?.trim().into()), "forge", full.split_once('-').map(|x| x.1).unwrap_or(&full), step)
        }
        From::NeoForge => {
            let v = match loader { Some(l) => l.to_string(), None => {
                let all: Vec<String> = neo_versions()?.into_iter().filter(|v| neo_minecraft(v).as_deref() == Some(version)).collect();
                all.iter().filter(|v| !v.contains('-')).max_by_key(|v| order(v)).or(all.iter().max_by_key(|v| order(v))).cloned().ok_or("NeoForge has no build for that version.")?
            } };
            let url = format!("{NEO}/{v}/neoforge-{v}-installer.jar");
            loader_installer(home, version, dir, &url, Sum::Sha256(page(&format!("{url}.sha256"))?.trim().into()), "neoforge", &v, step)
        }
        From::Mohist(p) => {
            let b = json(&format!("{MOHIST}/{p}/{version}/builds/latest"), &[])?;
            let n = b["id"].as_u64().ok_or("There is no build for that version.")?;
            download(&format!("{MOHIST}/{p}/{version}/builds/{n}/download"), &to, Sum::Sha256(text(&b["file_sha256"])?), &got)?;
            done(java_for(version), false, format!("build {n}"))
        }
        From::Arclight(l) => {
            let all = json(ARCLIGHT, &[])?;
            let (r, a) = arr(&all).flat_map(|r| arr(&r["assets"]).map(move |a| (r, a))).find(|(_, a)| a["name"].as_str().and_then(|n| arclight_minecraft(n, l)) == Some(version)).ok_or("Arclight has no build for that version.")?;
            github_file(a, &to, step)?;
            done(java_for(version), r["prerelease"] == true, r["tag_name"].as_str().unwrap_or("").replace('/', " "))
        }
        From::Sponge => {
            let v = json(SPONGE, &[("recommended", "true"), ("tags", &format!("minecraft:{version}"))])?;
            let full = v["artifacts"].as_object().and_then(|o| o.keys().next()).ok_or("Sponge has no build for that version.")?.clone();
            check_version(&full)?;
            let v = json(&format!("{SPONGE}/{full}"), &[])?;
            let a = arr(&v["assets"]).find(|a| a["classifier"] == "universal" && a["extension"] == "jar").ok_or("Sponge has no server download for that version.")?;
            download(&text(&a["downloadUrl"])?, &to, Sum::Sha1(text(&a["sha1"])?), &got)?;
            done(java_for(version), false, full)
        }
        From::Bungee => { download(BUNGEE, &to, Sum::None, &got)?; done(25, false, String::new()) }
        From::Geyser => {
            let b = json("https://download.geysermc.org/v2/projects/geyser/versions/latest/builds/latest", &[])?;
            download("https://download.geysermc.org/v2/projects/geyser/versions/latest/builds/latest/downloads/standalone", &to, Sum::Sha256(text(&b["downloads"]["standalone"]["sha256"])?), &got)?;
            done(25, false, format!("{} build {}", b["version"].as_str().unwrap_or(""), b["build"]))
        }
        From::Nukkit => {
            download(&format!("{NUKKIT}/file/maven-snapshots/cn/nukkit/nukkit?extension=jar"), &to, Sum::None, &got)?;
            done(21, false, String::new())
        }
        From::GitHub { repo, file, java } => {
            let r = json(&format!("https://api.github.com/repos/{repo}/releases/tags/{version}"), &[])?;
            github_file(arr(&r["assets"]).find(|a| a["name"] == file).ok_or("That version has no download.")?, &to, step)?;
            done(java, false, String::new())
        }
        From::Bedrock { preview } => {
            let (url, now) = bedrock(preview)?;
            if now != version { return Err(format!("Mojang only offers the newest Bedrock server, which is {now}.")) }
            let zip = dir.join("bedrock.zip");
            download(&url, &zip, Sum::None, &got)?;
            let r = unzip_keeping(&zip, dir);
            let _ = fs::remove_file(zip);
            r?;
            Ok(Installed { launch: Launch::Program("bedrock_server.exe".into()), java: 0, early_build: preview, exact: None, build: String::new() })
        }
        From::PocketMine => {
            let r = json(&format!("https://api.github.com/repos/pmmp/PocketMine-MP/releases/tags/{version}"), &[])?;
            let asset = |n: &str| arr(&r["assets"]).find(|a| a["name"] == n).cloned().ok_or("That version has no download.");
            let info = dir.join("build_info.json");
            github_file(&asset("build_info.json")?, &info, step)?;
            let php = serde_json::from_slice::<Value>(&fs::read(&info).say("Could not read the download")?).ok().and_then(|v| v["php_version"].as_str().map(String::from)).unwrap_or("8.4".into());
            let _ = fs::remove_file(info);
            github_file(&asset("PocketMine-MP.phar")?, &dir.join("PocketMine-MP.phar"), step)?;
            let rel = json(&format!("https://api.github.com/repos/pmmp/PHP-Binaries/releases/tags/pm5-php-{php}-latest"), &[])?;
            let a = arr(&rel["assets"]).find(|a| a["name"].as_str().is_some_and(|n| n.contains("Windows-x64") && n.ends_with(".zip") && !n.contains("debug"))).ok_or("The PHP this needs was not found.")?;
            let zip = dir.join("php.zip");
            github_file(a, &zip, step)?;
            let r = unzip(&zip, dir, false);
            let _ = fs::remove_file(zip);
            r?;
            Ok(Installed { launch: Launch::Php("PocketMine-MP.phar".into()), java: 0, early_build: false, exact: None, build: format!("PHP {php}") })
        }
        From::Own => done(25, false, String::new()),
    }
}

fn newest_stable(v: &Value) -> Res<String> {
    let v = text(&arr(v).find(|x| x["stable"] == true).or(v.get(0)).ok_or("The version list came back empty.")?["version"])?;
    check_version(&v)?;
    Ok(v)
}

/// Bedrock updates come as a full copy: keep the settings that are already there.
fn unzip_keeping(zip: &Path, dir: &Path) -> Res<()> {
    let keep = ["server.properties", "allowlist.json", "permissions.json"];
    let old: Vec<_> = keep.iter().filter_map(|k| fs::read(dir.join(k)).ok().map(|b| (k, b))).collect();
    unzip(zip, dir, false)?;
    for (k, b) in old { fs::write(dir.join(k), b).say("Could not keep your settings")? }
    Ok(())
}

/// Forge and NeoForge both ship an installer that builds the server in place.
#[allow(clippy::too_many_arguments)]
fn loader_installer(home: &Path, mc: &str, dir: &Path, url: &str, sum: Sum, name: &str, ver: &str, step: Step) -> Res<Installed> {
    let tool = dir.join("installer.jar");
    download(url, &tool, sum, &|d, t| step("server", d, t, ""))?;
    let j = java_for(mc);
    let java = ensure_java(home, j, &|d, t| step("java", d, t, ""))?;
    let r = run(&java, &["-jar", "installer.jar", "--installServer"], dir, step);
    let _ = fs::remove_file(&tool);
    let _ = fs::remove_file(dir.join("installer.jar.log"));
    r.map_err(|e| format!("The {name} installer did not finish. {e}"))?;
    let args = fs::read_dir(dir.join(if name == "forge" { "libraries/net/minecraftforge/forge" } else { "libraries/net/neoforged/neoforge" })).into_iter().flatten().flatten()
        .map(|e| e.path().join("win_args.txt")).filter(|p| p.is_file()).max_by_key(|p| p.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().contains(ver)));
    let launch = match args {
        Some(a) => Launch::Args(a.strip_prefix(dir).unwrap_or(&a).to_string_lossy().replace('\\', "/")),
        None => Launch::Jar(fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok())
            .find(|n| n.starts_with(name) && n.ends_with(".jar")).ok_or("The installer finished but left no server to start.")?),
    };
    Ok(Installed { launch, java: j, early_build: ver.contains("beta") || ver.contains("alpha"), exact: None, build: ver.into() })
}

/// Run an installer to the end, passing on what it says.
fn run(java: &Path, args: &[&str], dir: &Path, step: Step) -> Res<()> {
    let mut c = Command::new(java).args(args).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .env("JAVA_HOME", java.parent().and_then(|p| p.parent()).unwrap_or(java)).creation_flags(0x0800_0000).spawn().say("Could not start the installer")?;
    let mut err = c.stderr.take().unwrap();
    let side = std::thread::spawn(move || { let mut s = vec![]; let _ = err.read_to_end(&mut s); String::from_utf8_lossy(&s).into_owned() });
    let mut last = String::new();
    let mut r = BufReader::new(c.stdout.take().unwrap());
    let mut buf = vec![];
    while matches!(r.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
        let l = String::from_utf8_lossy(&buf).trim().to_string();
        buf.clear();
        if !l.is_empty() { step("install", 0, 0, &l); last = l }
    }
    let ok = c.wait().say("The installer stopped")?.success();
    let err = side.join().unwrap_or_default();
    if ok { Ok(()) } else { Err(format!("It said: {}", err.lines().rev().find(|l| !l.trim().is_empty() && !l.starts_with([' ', '\t'])).unwrap_or(&last))) }
}

/// The only places Modrinth lets packs download from.
pub const PACK_SITES: [&str; 4] = ["https://cdn.modrinth.com/", "https://github.com/", "https://raw.githubusercontent.com/", "https://gitlab.com/"];

// ---- modpacks ------------------------------------------------------------

pub fn pack_search(query: &str) -> Res<Value> {
    let facets = json!([["project_type:modpack"], ["server_side:required", "server_side:optional"]]).to_string();
    let v = json("https://api.modrinth.com/v2/search", &[("query", query), ("limit", "24"), ("index", if query.is_empty() { "downloads" } else { "relevance" }), ("facets", &facets)])?;
    Ok(arr(&v["hits"]).map(|h| json!({ "project": h["project_id"], "title": h["title"], "about": h["description"], "icon": h["icon_url"], "downloads": h["downloads"] })).collect())
}

pub fn pack_versions(project: &str) -> Res<Value> {
    check_version(project)?;
    let v = json(&format!("https://api.modrinth.com/v2/project/{project}/version"), &[])?;
    Ok(arr(&v).take(60).map(|x| json!({ "id": x["id"], "name": x["version_number"], "game": x["game_versions"], "loaders": x["loaders"], "type": x["version_type"] })).collect())
}

/// Download a Modrinth pack, set up the loader it asks for, then its server files.
pub fn install_pack(home: &Path, version_id: &str, dir: &Path, step: Step) -> Res<(Kind, String, Installed)> {
    check_version(version_id)?;
    let v = json(&format!("https://api.modrinth.com/v2/version/{version_id}"), &[])?;
    let f = arr(&v["files"]).find(|f| f["primary"] == true).or(v["files"].get(0)).ok_or("That pack has nothing to download.")?;
    if !f["filename"].as_str().unwrap_or("").ends_with(".mrpack") { return Err("That pack is not in a form Kiln can read.".into()) }
    let pack = dir.join("pack.mrpack");
    download(&text(&f["url"])?, &pack, Sum::Sha1(text(&f["hashes"]["sha1"])?), &|d, t| step("pack", d, t, ""))?;
    let tmp = dir.join(".pack");
    let r = (|| {
        unzip(&pack, &tmp, false)?;
        let index: Value = serde_json::from_slice(&fs::read(tmp.join("modrinth.index.json")).say("The pack has no list of files")?).say("The pack's list of files is damaged")?;
        let need: HashMap<String, String> = index["dependencies"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
        let mc = need.get("minecraft").ok_or("The pack does not say which Minecraft it is for.")?.clone();
        let (id, loader) = [("fabric-loader", "fabric"), ("neoforge", "neoforge"), ("forge", "forge"), ("quilt-loader", "quilt")].iter()
            .find_map(|(k, id)| need.get(*k).map(|v| (*id, v.clone()))).ok_or("This pack uses a mod loader Kiln does not know.")?;
        let kind = Kind::find(id).unwrap();
        let mut made = install(home, kind, &mc, Some(&loader), dir, step)?;
        made.build = format!("{} {}", id, loader);
        let files: Vec<&Value> = arr(&index["files"]).filter(|f| f["env"]["server"] != "unsupported").collect();
        for (n, f) in files.iter().enumerate() {
            step("mods", n as u64, files.len() as u64, "");
            let path = safe_path(dir, f["path"].as_str().unwrap_or(""))?;
            if let Some(p) = path.parent() { fs::create_dir_all(p).say("Could not make a folder")? }
            let url = text(&f["downloads"][0])?;
            if !PACK_SITES.iter().any(|h| url.starts_with(h)) { return Err("The pack points to a download site that is not allowed.".into()) }
            download(&url, &path, Sum::Sha1(text(&f["hashes"]["sha1"])?), &|_, _| {})?;
        }
        for o in ["overrides", "server-overrides"] { if tmp.join(o).is_dir() { copy_tree(&tmp.join(o), dir)? } }
        Ok((kind, mc, made))
    })();
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::remove_file(&pack);
    r
}

/// Join a relative path from outside onto `dir`, refusing any way out of it.
pub fn safe_path(dir: &Path, rel: &str) -> Res<PathBuf> {
    let mut p = dir.to_path_buf();
    for part in rel.split(['/', '\\']).filter(|x| !x.is_empty()) {
        let bad = part == "." || part == ".." || part.ends_with(['.', ' ']) || part.chars().any(|c| c.is_control() || ":*?\"<>|".contains(c));
        if bad { return Err(format!("\"{rel}\" is not a usable path.")) }
        p.push(part);
    }
    // Links could lead elsewhere even when the names look fine.
    let mut at = p.as_path();
    while at != dir {
        if fs::symlink_metadata(at).is_ok_and(|m| m.file_type().is_symlink()) { return Err("Kiln does not follow links out of a server's folder.".into()) }
        match at.parent() { Some(x) => at = x, None => break }
    }
    Ok(p)
}

pub fn copy_tree(from: &Path, to: &Path) -> Res<()> {
    fs::create_dir_all(to).say("Could not make a folder")?;
    for e in fs::read_dir(from).say("Could not read the folder")? {
        let e = e.say("Could not read the folder")?;
        let k = e.file_type().say("Could not read the folder")?;
        if k.is_dir() { copy_tree(&e.path(), &to.join(e.file_name()))? } else if k.is_file() { fs::copy(e.path(), to.join(e.file_name())).say("Could not copy a file")?; }
    }
    Ok(())
}

/// The newest stable loader for a Minecraft version.
pub fn newest_loader(loader: &str, mc: &str) -> Res<String> {
    let none = || format!("There is no {loader} for Minecraft {mc}.");
    match loader {
        "fabric" => newest_stable(&json("https://meta.fabricmc.net/v2/versions/loader", &[])?),
        "quilt" => arr(&json("https://meta.quiltmc.org/v3/versions/loader", &[])?).filter_map(|x| x["version"].as_str()).find(|v| is_release(v)).map(String::from).ok_or_else(none),
        "forge" => forge_builds()?.into_iter().filter(|b| b.0 == mc).max_by_key(|b| order(&b.1)).and_then(|b| b.1.split_once('-').map(|x| x.1.to_string())).ok_or_else(none),
        _ => { let all: Vec<String> = neo_versions()?.into_iter().filter(|v| neo_minecraft(v).as_deref() == Some(mc)).collect(); all.iter().filter(|v| !v.contains('-')).max_by_key(|v| order(v)).or(all.iter().max_by_key(|v| order(v))).cloned().ok_or_else(none) }
    }
}

/// Add a mod loader to a player's Minecraft. Gives back the version to pick in the launcher.
pub fn client_loader(home: &Path, minecraft: &Path, loader: &str, version: &str, mc: &str, say: &dyn Fn(&str)) -> Res<String> {
    check_version(version)?; check_version(mc)?;
    let ready = |id: &str| minecraft.join("versions").join(id).join(format!("{id}.json"));
    if loader == "fabric" || loader == "quilt" {
        let v = json(&if loader == "fabric" { format!("https://meta.fabricmc.net/v2/versions/loader/{mc}/{version}/profile/json") } else { format!("https://meta.quiltmc.org/v3/versions/loader/{mc}/{version}/profile/json") }, &[])?;
        let id = text(&v["id"])?;
        check_version(&id)?;
        let to = ready(&id);
        fs::create_dir_all(to.parent().unwrap()).say("Could not add the loader to Minecraft")?;
        crate::store::write_safely(&to, &serde_json::to_vec_pretty(&v).map_err(|x| x.to_string())?)?;
        return Ok(id);
    }
    let (url, sum) = if loader == "forge" { let u = format!("{FORGE}/{mc}-{version}/forge-{mc}-{version}-installer.jar"); let s = Sum::Sha1(page(&format!("{u}.sha1"))?.trim().into()); (u, s) }
        else { let u = format!("{NEO}/{version}/neoforge-{version}-installer.jar"); let s = Sum::Sha256(page(&format!("{u}.sha256"))?.trim().into()); (u, s) };
    let work = home.join("cache").join(format!("{loader}-{version}"));
    fs::create_dir_all(&work).say("Could not make a folder")?;
    let r = (|| {
        let tool = work.join("installer.jar");
        download(&url, &tool, sum, &|_, _| {})?;
        let id = {
            use std::io::Read;
            let mut z = zip::ZipArchive::new(fs::File::open(&tool).say("Could not open the installer")?).say("The installer is damaged")?;
            let mut read = |n: &str| { let mut s = String::new(); z.by_name(n).ok()?.read_to_string(&mut s).ok()?; serde_json::from_str::<Value>(&s).ok() };
            read("version.json").and_then(|v| v["id"].as_str().map(String::from)).or_else(|| read("install_profile.json").and_then(|v| v["versionInfo"]["id"].as_str().map(String::from))).ok_or("The installer does not say what it installs.")?
        };
        check_version(&id)?;
        if ready(&id).exists() { return Ok(id) }
        let java = ensure_java(home, java_for(mc).max(17), &|_, _| {})?;
        let at = minecraft.to_string_lossy().into_owned();
        run(&java, &["-jar", "installer.jar", "--installClient", &at], &work, &|_, _, _, l| say(l)).map_err(|e| format!("{loader} could not be added by itself. Save the mod pack from the link's web page and open it in the Modrinth App instead. {e}"))?;
        if ready(&id).exists() { Ok(id) } else { Err(format!("The {loader} installer finished but added nothing.")) }
    })();
    let _ = fs::remove_dir_all(&work);
    r
}

/// Is the right Java already here?
pub fn has_java(home: &Path, major: u32) -> bool { major == 0 || java_exe(home, major).exists() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_sort_like_people_expect() {
        assert_eq!(newest_first(["1.9", "26.1", "1.21.10", "1.21.9", "26.1"].map(String::from).to_vec()), ["26.1", "1.21.10", "1.21.9", "1.9"]);
        for (v, mc) in [("21.1.200", "1.21.1"), ("21.0.10-beta", "1.21"), ("26.4.0.31-beta", "26.4"), ("26.4.1.5-beta", "26.4.1"), ("20.2.3-beta", "1.20.2")] { assert_eq!(neo_minecraft(v).unwrap(), mc) }
        assert!(neo_minecraft("0.25w14craftmine.3-beta").is_none());
        assert_eq!(arclight_minecraft("arclight-forge-1.20.1-1.0.6.jar", "forge"), Some("1.20.1"));
    }
    #[test]
    fn paths_stay_inside() {
        let d = std::env::temp_dir();
        for bad in ["../x", "a/../../x", "C:/x", "a\\..\\..\\b", "x:stream", "nul."] { assert!(safe_path(&d, bad).is_err(), "{bad}") }
        assert_eq!(safe_path(&d, "mods/a b.jar").unwrap(), d.join("mods").join("a b.jar"));
    }
}
