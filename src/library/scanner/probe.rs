//! ffprobe: container, duration, streams, tags and chapters of a file.

use super::*;

/// Reads container, duration and every stream with ffprobe. Returns false
/// when ffprobe is missing or cannot read the file.
pub fn probe(ffprobe: &str, file: &mut MediaFile) -> bool {
    probe_tags(ffprobe, file).is_some()
}

/// Like [`probe`], and gives back the file's tags (title, artist, album …) too.
pub fn probe_tags(ffprobe: &str, file: &mut MediaFile) -> Option<Value> {
    let out = Command::new(ffprobe)
        .args(["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams", "-show_chapters"])
        .arg(&file.path)
        .output();
    let Ok(out) = out else { return None };
    if !out.status.success() {
        return None;
    }
    let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) else {
        return None;
    };
    let fmt = &v["format"];
    file.format_name = fmt["format_name"].as_str().unwrap_or("").to_string();
    file.duration_ms = fmt["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .map(|d| (d * 1000.0) as u64)
        .unwrap_or(0);
    file.bitrate = fmt["bit_rate"]
        .as_str()
        .and_then(|d| d.parse().ok())
        .unwrap_or(0);
    file.streams.clear();
    if let Some(streams) = v["streams"].as_array() {
        for s in streams {
            if let Some(x) = stream_of(s) { file.streams.push(x); }
        }
    }
    // Credits markers: a
    // chapter whose name says credits marks where they start.
    file.credits_ms = v["chapters"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|c| is_credits_title(c["tags"]["title"].as_str().unwrap_or("")))
                .filter_map(|c| c["start_time"].as_str().and_then(|t| t.parse::<f64>().ok()))
                .map(|t| (t * 1000.0) as u64)
                .collect()
        })
        .unwrap_or_default();
    // HDR10+ metadata sits in the frames, not the stream header: look at the
    // first frame of PQ video only.
    if let Some(v) = file.streams.iter_mut().find(|s| s.kind == "video" && s.color_transfer == "smpte2084") {
        let frames = Command::new(ffprobe)
            .args(["-v", "quiet", "-print_format", "json", "-select_streams", "v:0", "-read_intervals", "%+#1", "-show_frames", "-show_entries", "frame=side_data_list"])
            .arg(&file.path)
            .output();
        if let Ok(o) = frames {
            v.hdr10plus = String::from_utf8_lossy(&o.stdout).contains("2094-40");
        }
    }
    file.probed = true;
    file.probe_version = crate::data::db::PROBE_VERSION;
    Some(crate::library::music::tags_of(&v))
}

/// One entry of ffprobe's "streams"; None for what is no picture, sound or subtitle (a cover, a font).
fn stream_of(s: &Value) -> Option<Stream> {
    let kind = match s["codec_type"].as_str().unwrap_or("") {
        "video" if s["disposition"]["attached_pic"].as_i64() == Some(1) => return None,
        k @ ("video" | "audio" | "subtitle") => k,
        _ => return None,
    };
    let pix = s["pix_fmt"].as_str().unwrap_or("");
    let bit_depth = s["bits_per_raw_sample"].as_str().and_then(|b| b.parse().ok()).unwrap_or(match kind {
        _ if pix.contains("10") => 10,
        _ if pix.contains("12") => 12,
        "video" => 8,
        _ => 0,
    });
    Some(Stream {
        kind: kind.into(),
        index: s["index"].as_u64().unwrap_or(0) as u32,
        codec: s["codec_name"].as_str().unwrap_or("").to_string(),
        language: s["tags"]["language"].as_str().unwrap_or("").to_string(),
        channels: s["channels"].as_u64().unwrap_or(0) as u32,
        width: s["width"].as_u64().unwrap_or(0) as u32,
        height: s["height"].as_u64().unwrap_or(0) as u32,
        bit_depth,
        default: s["disposition"]["default"].as_i64() == Some(1),
        title: stream_title(s).to_string(),
        forced: subtitle_flags(s).0,
        sdh: subtitle_flags(s).1,
        profile: s["profile"].as_str().unwrap_or("").to_string(),
        color_transfer: s["color_transfer"].as_str().unwrap_or("").to_string(),
        hdr10plus: false,
        dovi: s["side_data_list"].to_string().contains("DOVI")
            || matches!(s["codec_tag_string"].as_str().unwrap_or(""), "dvhe" | "dvh1" | "dav1" | "dva1" | "dvav"),
        channel_layout: s["channel_layout"].as_str().unwrap_or("").to_string(),
    })
}

/// Everything about a file for "Media info", read now: more than is kept in the library (level, frame rate,
/// colours, the bitrate of each stream …). Empty values are left out. None when ffprobe cannot read it.
pub fn media_details(ffprobe: &str, path: &str) -> Option<Value> {
    let out = Command::new(ffprobe).args(["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams"]).arg(path).output().ok()?;
    if !out.status.success() { return None; }
    let v = serde_json::from_slice::<Value>(&out.stdout).ok()?;
    let number = |x: &Value| x.as_str().and_then(|t| t.parse::<f64>().ok()).or(x.as_f64()).filter(|n| *n > 0.0);
    let streams: Vec<Value> = v["streams"].as_array().into_iter().flatten().filter_map(|s| {
        let mut o = serde_json::to_value(stream_of(s)?).ok()?;
        // (Matroska keeps a stream's bitrate as a tag, when it has one.)
        let bitrate = [&s["bit_rate"], &s["tags"]["BPS"], &s["tags"]["BPS-eng"]].into_iter().find_map(number);
        let mut more = vec![("bitrate", bitrate.map(|b| Value::from((b / 1000.0).round() as u64)))];
        let text = |k: &str| s[k].as_str().filter(|t| !t.is_empty() && *t != "unknown" && *t != "unspecified").map(Value::from);
        if s["codec_type"] == "video" {
            let (w, h) = (s["width"].as_f64().unwrap_or(0.0), s["height"].as_f64().unwrap_or(0.0));
            let sar = s["sample_aspect_ratio"].as_str().and_then(|r| ratio(r, ':')).unwrap_or(1.0);
            let coded = (s["coded_width"].as_u64().unwrap_or(0), s["coded_height"].as_u64().unwrap_or(0));
            more.extend([
                ("level", level_name(s["codec_name"].as_str().unwrap_or(""), s["level"].as_i64().unwrap_or(0)).map(Value::from)),
                ("frame_rate", s["avg_frame_rate"].as_str().and_then(|r| ratio(r, '/')).or_else(|| s["r_frame_rate"].as_str().and_then(|r| ratio(r, '/')))
                    .map(|r| Value::from((r * 1000.0).round() / 1000.0))),
                ("aspect", (w > 0.0 && h > 0.0).then(|| Value::from((w * sar / h * 100.0).round() / 100.0))),
                ("pixel_aspect", (sar != 1.0).then(|| text("sample_aspect_ratio")).flatten()),
                ("coded", (coded.0 > 0 && coded.1 > 0).then(|| Value::from(format!("{}×{}", coded.0, coded.1)))),
                ("chroma", s["pix_fmt"].as_str().and_then(chroma).map(Value::from)),
                ("chroma_location", text("chroma_location")),
                ("color_space", text("color_space")),
                ("color_primaries", text("color_primaries")),
                ("color_range", text("color_range")),
                ("refs", number(&s["refs"]).map(|n| Value::from(n as u64))),
                ("interlaced", matches!(s["field_order"].as_str(), Some("tt" | "bb" | "tb" | "bt")).then_some(Value::Bool(true))),
                ("dovi_profile", s["side_data_list"].as_array().into_iter().flatten().find_map(|d| d["dv_profile"].as_u64()).map(Value::from)),
            ]);
        } else if s["codec_type"] == "audio" {
            more.push(("sample_rate", number(&s["sample_rate"]).map(|n| Value::from(n as u64))));
        }
        for (k, x) in more { if let Some(x) = x { o[k] = x; } }
        Some(o)
    }).collect();
    Some(serde_json::json!({"bitrate": number(&v["format"]["bit_rate"]).map(|b| (b / 1000.0).round() as u64),
        "duration": number(&v["format"]["duration"]).map(|d| (d * 1000.0) as u64), "streams": streams}))
}

/// "24000/1001" or "16:9" as a number; None for "0/0" and "0:1".
fn ratio(r: &str, sign: char) -> Option<f64> {
    let (a, b) = r.split_once(sign)?;
    let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
    (a > 0.0 && b > 0.0).then_some(a / b)
}

/// A video's level as it is written ("4.1"), from the number in the stream.
fn level_name(codec: &str, level: i64) -> Option<String> {
    if level <= 0 { return None; }
    match codec {
        "hevc" => Some(format!("{:.1}", level as f64 / 30.0)),
        "h264" => Some(format!("{:.1}", level as f64 / 10.0)),
        "av1" => Some(format!("{}.{}", 2 + (level >> 2), level & 3)),
        _ => None,
    }
}

/// The chroma subsampling of a pixel format ("yuv420p10le" is 4:2:0).
fn chroma(pix: &str) -> Option<&'static str> {
    if pix.contains("420") || pix.starts_with("nv12") || pix.starts_with("p010") { Some("4:2:0") }
    else if pix.contains("422") { Some("4:2:2") }
    else if pix.contains("444") { Some("4:4:4") }
    else { None }
}

/// Every chapter of a file: (start ms, end ms, title). Untitled ones are named "Chapter N".
/// Chapters read before, by file (with its size and time of change, so a replaced file is read again).
type ChapterCache = std::collections::HashMap<String, (u64, Option<std::time::SystemTime>, Vec<(u64, u64, String)>)>;
static CHAPTERS: std::sync::Mutex<Option<ChapterCache>> = std::sync::Mutex::new(None);
/// How many files the chapter cache keeps before it starts over.
const CHAPTERS_KEPT: usize = 2000;

/// [`read_chapters`], remembered: ffprobe costs about half a second on a NAS, and players ask for the
/// chapters of a video several times (opening it, starting it, the seek bar). A file ffprobe could not read
/// is not remembered, so it is tried again next time.
pub fn read_chapters_cached(ffprobe: &str, path: &str) -> Option<Vec<(u64, u64, String)>> {
    let stamp = std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()));
    if let Some((len, modified)) = stamp {
        let cache = CHAPTERS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((l, m, list)) = cache.as_ref().and_then(|c| c.get(path)) {
            if *l == len && *m == modified { return Some(list.clone()); }
        }
    }
    let list = crate::server::outside(|| read_chapters(ffprobe, path))?;
    if let Some((len, modified)) = stamp {
        let mut cache = CHAPTERS.lock().unwrap_or_else(|e| e.into_inner());
        let c = cache.get_or_insert_with(Default::default);
        if c.len() >= CHAPTERS_KEPT { c.clear(); }
        c.insert(path.to_string(), (len, modified, list.clone()));
    }
    Some(list)
}

pub fn read_chapters(ffprobe: &str, path: &str) -> Option<Vec<(u64, u64, String)>> {
    let out = Command::new(ffprobe).args(["-v", "quiet", "-print_format", "json", "-show_chapters"]).arg(path).output().ok()?;
    if !out.status.success() { return None; }
    Some(parse_chapters(&serde_json::from_slice::<Value>(&out.stdout).ok()?))
}

/// A stream's title: in MP4 files ffprobe calls it "name".
fn stream_title(s: &Value) -> &str {
    s["tags"]["title"].as_str().or(s["tags"]["name"].as_str()).unwrap_or("")
}

/// (forced, for the hard of hearing) of a subtitle stream, from its disposition or its title.
pub fn subtitle_flags(s: &Value) -> (bool, bool) {
    if s["codec_type"].as_str() != Some("subtitle") { return (false, false); }
    let title = stream_title(s).to_lowercase();
    let word = |w: &str| title.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    let forced = s["disposition"]["forced"].as_i64() == Some(1) || title.contains("forced") || title.contains("erzwungen") || title.contains("forcé");
    let sdh = s["disposition"]["hearing_impaired"].as_i64() == Some(1) || word("sdh") || word("cc") || title.contains("hearing") || title.contains("schwerhörig") || title.contains("hörgeschädigt");
    (forced, sdh)
}

pub fn parse_chapters(v: &Value) -> Vec<(u64, u64, String)> {
    let secs = |c: &Value, k: &str| c[k].as_str().and_then(|t| t.parse::<f64>().ok()).map(|t| (t * 1000.0).max(0.0) as u64);
    v["chapters"].as_array().map(|a| a.iter().enumerate().filter_map(|(i, c)| {
        let (s, e) = (secs(c, "start_time")?, secs(c, "end_time").unwrap_or(0));
        let title = c["tags"]["title"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from).unwrap_or_else(|| format!("Chapter {}", i + 1));
        Some((s, e.max(s), title))
    }).collect()).unwrap_or_default()
}
