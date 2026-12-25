// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure library file classification and download formatting helpers mirroring
//! `src/zen/library/ZenLibraryUtils.sys.mjs`.

const DOCUMENT_EXTENSIONS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "rtf", "odt", "ods", "odp",
    "csv", "epub", "pages", "numbers", "key",
];
const ARCHIVE_EXTENSIONS: &[&str] = &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "tgz", "zst"];
const APP_EXTENSIONS: &[&str] = &[
    "dmg", "pkg", "exe", "msi", "app", "deb", "rpm", "appimage", "apk", "jar",
];

const NOT_DRAWN_MIME_TYPES: &[&str] = &[
    "image/svg+xml",
    "image/heic",
    "image/heic-sequence",
    "image/heif",
    "image/heif-sequence",
    "image/jxl",
    "image/tiff",
    "image/x-canon-cr2",
    "image/x-nikon-nef",
    "image/x-sony-arw",
    "image/x-adobe-dng",
];

/// Returns the lowercased file extension (without dot) for a filename or path,
/// or `""` when there is none (including dotfiles like `.gitignore`).
pub fn extension_of(file_name: Option<&str>) -> String {
    let Some(raw) = file_name else {
        return String::new();
    };
    let name = raw.rsplit(['/', '\\']).next().unwrap_or("");
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// Returns `"image"`, `"video"`, or `"audio"` based on MIME type with `mkv`/`ogg` overrides.
pub fn media_kind_of(content_type: &str, extension: &str) -> Option<&'static str> {
    for kind in ["image", "video", "audio"] {
        if content_type.starts_with(kind) && content_type.as_bytes().get(kind.len()) == Some(&b'/')
        {
            return Some(kind);
        }
    }
    match extension {
        "mkv" => Some("video"),
        "ogg" => Some("audio"),
        _ => None,
    }
}

/// Returns the library filter group name for a file's MIME type and extension.
pub fn file_group_of(content_type: &str, extension: &str) -> Option<&'static str> {
    if let Some(kind) = media_kind_of(content_type, extension) {
        return Some(if kind == "image" { "images" } else { kind });
    }
    if DOCUMENT_EXTENSIONS.contains(&extension) {
        Some("documents")
    } else if ARCHIVE_EXTENSIONS.contains(&extension) {
        Some("archives")
    } else if APP_EXTENSIONS.contains(&extension) {
        Some("apps")
    } else {
        None
    }
}

/// Returns whether a MIME type is a raster image format the browser renders directly as a thumbnail.
pub fn can_draw_thumbnail(content_type: &str) -> bool {
    content_type.starts_with("image/") && !NOT_DRAWN_MIME_TYPES.contains(&content_type)
}

/// Maps a download reputation-check verdict string to its Fluent message ID.
pub fn download_blocked_l10n_id(
    verdict: Option<&str>,
    uncommon: &str,
    insecure: &str,
    unwanted: &str,
) -> &'static str {
    if let Some(v) = verdict {
        if v == uncommon {
            return "downloads-blocked-uncommon";
        }
        if v == insecure {
            return "downloads-blocked-potentially-insecure";
        }
        if v == unwanted {
            return "downloads-blocked-potentially-unwanted";
        }
    }
    "downloads-blocked-malware"
}

/// Returns whether a stopped download can be retried.
pub fn can_retry_download(
    stopped: bool,
    succeeded: bool,
    blocked: bool,
    canceled: bool,
    has_error: bool,
) -> bool {
    stopped && !succeeded && !blocked && (canceled || has_error)
}

/// Joins download transfer progress, optional speed rate, and optional time left.
pub fn format_transfer_text(
    current: &str,
    current_unit: &str,
    total: Option<(&str, &str)>,
    has_progress: bool,
    rate: &str,
    time_left: &str,
) -> String {
    let mut parts = Vec::with_capacity(3);
    if !has_progress {
        parts.push(format!("{current} {current_unit}"));
        if !rate.is_empty() {
            parts.push(rate.to_owned());
        }
    } else {
        let (total_val, total_unit) = total.unwrap_or(("", ""));
        let transfer = if current_unit == total_unit {
            format!("{current}/{total_val} {total_unit}")
        } else {
            format!("{current} {current_unit}/{total_val} {total_unit}")
        };
        parts.push(transfer);
        if !rate.is_empty() {
            parts.push(rate.to_owned());
        }
        if !time_left.is_empty() {
            parts.push(time_left.to_owned());
        }
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_handles_paths_case_and_dotfiles() {
        assert_eq!(extension_of(Some("/tmp/dir/Photo.PNG")), "png");
        assert_eq!(extension_of(Some(r"C:\Users\me\archive.tar.GZ")), "gz");
        assert_eq!(extension_of(Some(".gitignore")), "");
        assert_eq!(extension_of(Some("noext")), "");
        assert_eq!(extension_of(Some("dir.v1/file")), "");
        assert_eq!(extension_of(None), "");
    }

    #[test]
    fn media_kind_group_and_thumbnail_classification() {
        assert_eq!(media_kind_of("image/png", "png"), Some("image"));
        assert_eq!(media_kind_of("video/webm", "webm"), Some("video"));
        assert_eq!(media_kind_of("audio/mpeg", "mp3"), Some("audio"));
        assert_eq!(media_kind_of("", "mkv"), Some("video"));
        assert_eq!(media_kind_of("application/ogg", "ogg"), Some("audio"));
        assert_eq!(media_kind_of("application/pdf", "pdf"), None);

        assert_eq!(file_group_of("image/jpeg", "jpg"), Some("images"));
        assert_eq!(file_group_of("", "mkv"), Some("video"));
        assert_eq!(file_group_of("application/ogg", "ogg"), Some("audio"));
        assert_eq!(file_group_of("application/pdf", "pdf"), Some("documents"));
        assert_eq!(file_group_of("", "7z"), Some("archives"));
        assert_eq!(file_group_of("", "appimage"), Some("apps"));
        assert_eq!(file_group_of("application/octet-stream", "bin"), None);

        assert!(can_draw_thumbnail("image/png"));
        assert!(can_draw_thumbnail("image/webp"));
        assert!(!can_draw_thumbnail("image/svg+xml"));
        assert!(!can_draw_thumbnail("image/heic"));
        assert!(!can_draw_thumbnail("image/x-adobe-dng"));
        assert!(!can_draw_thumbnail("video/mp4"));
    }

    #[test]
    fn verdicts_retry_and_transfer_text() {
        assert_eq!(
            download_blocked_l10n_id(Some("u"), "u", "i", "w"),
            "downloads-blocked-uncommon"
        );
        assert_eq!(
            download_blocked_l10n_id(Some("i"), "u", "i", "w"),
            "downloads-blocked-potentially-insecure"
        );
        assert_eq!(
            download_blocked_l10n_id(Some("w"), "u", "i", "w"),
            "downloads-blocked-potentially-unwanted"
        );
        assert_eq!(
            download_blocked_l10n_id(Some("m"), "u", "i", "w"),
            "downloads-blocked-malware"
        );
        assert_eq!(
            download_blocked_l10n_id(None, "u", "i", "w"),
            "downloads-blocked-malware"
        );

        assert!(can_retry_download(true, false, false, true, false));
        assert!(can_retry_download(true, false, false, false, true));
        assert!(!can_retry_download(false, false, false, true, false));
        assert!(!can_retry_download(true, true, false, true, false));
        assert!(!can_retry_download(true, false, true, false, true));
        assert!(!can_retry_download(true, false, false, false, false));

        assert_eq!(
            format_transfer_text("12", "MB", None, false, "3 MB/s", "4s"),
            "12 MB · 3 MB/s"
        );
        assert_eq!(
            format_transfer_text("12", "MB", Some(("50", "MB")), true, "", "10s"),
            "12/50 MB · 10s"
        );
        assert_eq!(
            format_transfer_text(
                "156",
                "MB",
                Some(("1.07", "GB")),
                true,
                "3.2 MB/s",
                "1m 14s"
            ),
            "156 MB/1.07 GB · 3.2 MB/s · 1m 14s"
        );
    }
}
