//! 폴더 훑기, 소리 뽑기, 자막 읽고 쓰기. 경로를 아는 유일한 곳.

mod avi;
mod files;
mod lang;
mod loose;
mod run;
mod shape;
pub mod sound;
pub mod srt;
mod subtitles;
mod survey;
mod track;

use std::sync::RwLock;

use contract::{Kind, Place, Row, Settings, Target, Video};
use ports::{Fail, Found, Line, Media};

/// 실제 디스크를 다루는 [`Media`] 구현.
pub struct Disk {
    settings: RwLock<Settings>,
}

impl Disk {
    pub fn new() -> Disk {
        Disk {
            settings: RwLock::new(Settings::default()),
        }
    }

    fn settings(&self) -> Settings {
        self.settings
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Default for Disk {
    fn default() -> Self {
        Self::new()
    }
}

impl Media for Disk {
    type Sound = sound::Sound;

    fn set(&self, settings: &Settings) {
        let mut guard = self.settings.write().unwrap_or_else(|e| e.into_inner());
        *guard = settings.clone();
    }

    fn disks(&self) -> Vec<contract::Disk> {
        files::disks()
    }

    fn browse(&self, place: &Place, skip: usize, to: &str) -> Result<(Vec<Row>, bool), String> {
        let settings = self.settings();
        files::browse(&settings, place, skip, to)
    }

    fn survey(&self, targets: &[Target], from: &str, to: &str) -> Result<Vec<Found>, String> {
        let settings = self.settings();
        survey::survey(&settings, targets, from, to)
    }

    fn size(&self, video: &Video) -> Result<u64, Fail> {
        let settings = self.settings();
        files::size(&settings, video)
    }

    fn is_done(&self, video: &Video, kind: Kind, language: &str) -> bool {
        let settings = self.settings();
        subtitles::is_done(&settings, video, kind, language)
    }

    async fn open(&self, video: &Video, from: &str) -> Result<Self::Sound, Fail> {
        let (ffmpeg, path) = {
            let settings = self.settings();
            let ffmpeg = files::resolve_ffmpeg(settings.ffmpeg.as_deref());
            let (_, path) = files::video_path(&settings, video)?;
            (ffmpeg, path)
        };
        sound::Sound::open(&ffmpeg, path.as_os_str(), from).await
    }

    fn read_source(&self, video: &Video, from: &str, to: &str) -> Result<Option<Vec<Line>>, Fail> {
        let settings = self.settings();
        subtitles::read_source(&settings, video, from, to)
    }

    fn write(&self, video: &Video, kind: Kind, language: &str, lines: &[Line]) -> Result<(), Fail> {
        let settings = self.settings();
        subtitles::write(&settings, video, kind, language, lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Folder;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};
    use unicode_normalization::UnicodeNormalization;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("시각")
                .as_nanos();
            let dir =
                std::env::temp_dir().join(format!("media_{tag}_{}_{nanos}", std::process::id()));
            fs::create_dir_all(&dir).expect("임시 폴더");
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            #[cfg(unix)]
            if let Ok(rd) = fs::read_dir(&self.0) {
                use std::os::unix::fs::PermissionsExt;
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755));
                    }
                }
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn disk_with_folder(dir: &TempDir) -> Disk {
        let d = Disk::new();
        d.set(&Settings {
            folders: vec![Folder {
                id: 1,
                path: dir.0.to_string_lossy().into_owned(),
            }],
            ..Settings::default()
        });
        d
    }

    #[cfg(unix)]
    fn is_root() -> bool {
        let s = fs::read_to_string("/proc/self/status").unwrap_or_default();
        s.lines()
            .find_map(|l| l.strip_prefix("Uid:"))
            .and_then(|v| v.split_whitespace().next())
            .is_some_and(|u| u == "0")
    }

    #[test]
    fn 둘러보기_차례와_자막_표시() {
        let tmp = TempDir::new("browse");
        fs::create_dir(tmp.0.join("폴더10")).unwrap();
        fs::create_dir(tmp.0.join("폴더2")).unwrap();
        fs::create_dir(tmp.0.join(".숨김")).unwrap();
        let locked = tmp.0.join("잠긴폴더");
        fs::create_dir(&locked).unwrap();
        #[cfg(unix)]
        if !is_root() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        }

        let nfd_name: String = "한글10.mkv".nfd().collect();
        fs::write(tmp.0.join("한글2.mp4"), b"1234").unwrap();
        fs::write(tmp.0.join(&nfd_name), b"123456").unwrap();
        fs::write(tmp.0.join("한글10.ja.srt"), b"1").unwrap();
        fs::write(tmp.0.join("한글10.ko.srt"), b"1").unwrap();
        fs::write(tmp.0.join("한글2.srt"), b"1").unwrap();
        fs::write(tmp.0.join(".hidden.mp4"), b"1").unwrap();
        fs::write(tmp.0.join("notes.txt"), b"1").unwrap();

        let disk = disk_with_folder(&tmp);
        let (rows, more) = disk
            .browse(&Place::Path(tmp.0.to_string_lossy().into_owned()), 0, "ko")
            .unwrap();
        assert!(!more);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names.len(), 5, "숨김과 일반 파일은 빠진다: {names:?}");
        assert!(rows[0].dir && rows[1].dir && rows[2].dir);
        assert_eq!(rows[1].name, "폴더2");
        assert_eq!(rows[2].name, "폴더10");
        #[cfg(unix)]
        if !is_root() {
            assert!(!rows[0].can_open);
        }

        assert_eq!(rows[3].name, "한글2.mp4");
        assert_eq!(rows[3].size, 4);
        assert!(rows[3].subtitle && !rows[3].source && !rows[3].translated);

        assert_eq!(rows[4].size, 6);
        assert!(rows[4].source && rows[4].translated && !rows[4].subtitle);
    }

    #[test]
    fn 영상_목록은_재귀_자연순이고_빈폴더는_까닭만() {
        let tmp = TempDir::new("videos");
        fs::create_dir(tmp.0.join("10화")).unwrap();
        fs::create_dir(tmp.0.join("2화")).unwrap();
        fs::write(tmp.0.join("2화/ep10.mkv"), b"a").unwrap();
        fs::write(tmp.0.join("2화/ep2.mp4"), b"a").unwrap();
        fs::write(tmp.0.join("10화/ep1.avi"), b"a").unwrap();
        let locked = tmp.0.join("잠김");
        fs::create_dir(&locked).unwrap();
        #[cfg(unix)]
        if !is_root() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        }

        let disk = disk_with_folder(&tmp);
        let whole = |id| {
            disk.survey(&[Target::Folder(id, String::new())], "ja", "ko")
                .map(|found| found.into_iter().map(|f| f.video).collect::<Vec<_>>())
        };
        assert_eq!(
            whole(1).unwrap(),
            vec![
                Video(1, "2화/ep2.mp4".into()),
                Video(1, "2화/ep10.mkv".into()),
                Video(1, "10화/ep1.avi".into()),
            ]
        );

        let empty = TempDir::new("empty");
        let gone = tmp.0.join("missing");
        disk.set(&Settings {
            folders: vec![
                Folder {
                    id: 1,
                    path: empty.0.to_string_lossy().into_owned(),
                },
                Folder {
                    id: 2,
                    path: gone.to_string_lossy().into_owned(),
                },
            ],
            ..Settings::default()
        });
        assert_eq!(whole(1).unwrap_err(), "영상이 없습니다");
        let err = whole(2).unwrap_err();
        assert!(err.starts_with("디스크가 연결되지 않았습니다:"), "{err}");
    }

    #[test]
    fn 한_말의_여러_이름과_다른_형식_자막() {
        let tmp = TempDir::new("spellings");
        for name in [
            "a.mkv",
            "a.kor.srt",
            "b.mkv",
            "b.KO-kr.SRT",
            "c.mkv",
            "c.jpn.srt",
            "d.mkv",
            "d.smi",
            "e.mkv",
            "f.mkv",
            "g.mkv",
        ] {
            fs::write(tmp.0.join(name), "1\n00:00:00,000 --> 00:00:01,000\n글\n").unwrap();
        }
        // ass 는 대사 줄에 한글이 있어야 한국어 자막이다. 둘 가운데 하나라도 그러면 된다.
        for (name, said) in [
            ("e.ass", "Hello"),
            ("f.ass", "안녕"),
            ("g.ass", "Hello"),
            ("g.ssa", "안녕"),
        ] {
            let text = format!("Style: 굴림\nDialogue: 0,0:00:00.00,0:00:01.00,a,{said}\n");
            fs::write(tmp.0.join(name), text).unwrap();
        }
        let disk = disk_with_folder(&tmp);
        let found: Vec<_> = disk
            .survey(&[Target::Folder(1, String::new())], "ja", "ko")
            .unwrap()
            .into_iter()
            .map(|f| (f.source, f.translated))
            .collect();
        let (ko, ja) = ((false, true), (true, false));
        assert_eq!(found, [ko, ko, ja, ko, (false, false), ko, ko]);

        let (rows, _) = disk
            .browse(&Place::Folder(1, String::new()), 0, "ko")
            .unwrap();
        let flags: Vec<_> = rows
            .iter()
            .map(|r| (r.source, r.translated, r.subtitle))
            .collect();
        assert_eq!(
            flags,
            [
                (false, true, false),
                (false, true, false),
                (true, false, false),
                (false, true, true),
                (false, false, true),
                (false, true, true),
                (false, true, true),
            ]
        );
        // smi 는 원어로 읽지 않는다.
        assert!(
            disk.read_source(&Video(1, "d.mkv".into()), "ja", "ko")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn 표시없는_자막으로_완료와_원어를_가린다() {
        let tmp = TempDir::new("unmarked");
        let v_ko = Video(1, "한국.mp4".into());
        let v_ja = Video(1, "일본.mp4".into());
        fs::write(tmp.0.join("한국.mp4"), b"v").unwrap();
        fs::write(tmp.0.join("일본.mp4"), b"v").unwrap();
        fs::write(
            tmp.0.join("한국.srt"),
            "1\n00:00:00,000 --> 00:00:01,000\n안녕하세요\n",
        )
        .unwrap();
        fs::write(
            tmp.0.join("일본.srt"),
            "1\n00:00:00,000 --> 00:00:01,000\nこんにちは\n",
        )
        .unwrap();

        let disk = disk_with_folder(&tmp);
        assert!(disk.is_done(&v_ko, Kind::Translate, "ko"));
        assert!(!disk.is_done(&v_ko, Kind::Listen, "ja"));
        assert!(disk.read_source(&v_ko, "ja", "ko").unwrap().is_none());

        assert!(!disk.is_done(&v_ja, Kind::Translate, "ko"));
        assert!(disk.is_done(&v_ja, Kind::Listen, "ja"));
        let src = disk.read_source(&v_ja, "ja", "ko").unwrap().unwrap();
        assert_eq!(src[0].text, "こんにちは");
    }

    #[test]
    fn 쓰기는_이전_하나만_남기고_읽는시간을_늘린다() {
        let tmp = TempDir::new("write");
        let v = Video(1, "영화.mkv".into());
        fs::write(tmp.0.join("영화.mkv"), b"v").unwrap();
        let disk = disk_with_folder(&tmp);

        let first = vec![
            Line {
                start: 1.0,
                end: 1.1,
                text: "첫째".into(),
            },
            Line {
                start: 2.0,
                end: 3.0,
                text: "   ".into(),
            },
        ];
        disk.write(&v, Kind::Translate, "ko", &first).unwrap();

        let second = vec![Line {
            start: 1.0,
            end: 1.2,
            text: "둘째".into(),
        }];
        disk.write(&v, Kind::Translate, "ko", &second).unwrap();

        let third = vec![Line {
            start: 1.0,
            end: 1.2,
            text: "셋째".into(),
        }];
        disk.write(&v, Kind::Translate, "ko", &third).unwrap();

        let now = srt::parse(&fs::read(tmp.0.join("영화.srt")).unwrap());
        let old = srt::parse(&fs::read(tmp.0.join("영화.srt.이전")).unwrap());
        assert_eq!(now.len(), 1);
        assert_eq!(now[0].text, "셋째");
        assert!((now[0].end - 2.0).abs() < 1e-3);
        assert_eq!(old.len(), 1);
        assert_eq!(old[0].text, "둘째");
    }

    #[test]
    fn 번역은_표시없는_이름에_쓰고_다른_말은_말_이름으로_남긴다() {
        let tmp = TempDir::new("translated");
        let v = Video(1, "영화.mp4".into());
        fs::write(tmp.0.join("영화.mp4"), b"v").unwrap();
        fs::write(
            tmp.0.join("영화.srt"),
            "1\n00:00:00,000 --> 00:00:01,000\nこんにちは\n",
        )
        .unwrap();
        let disk = disk_with_folder(&tmp);
        let line = |text: &str| {
            vec![Line {
                start: 0.0,
                end: 1.0,
                text: text.into(),
            }]
        };

        disk.write(&v, Kind::Translate, "en", &line("How are you?"))
            .unwrap();
        assert!(disk.is_done(&v, Kind::Translate, "en"));
        assert!(!disk.is_done(&v, Kind::Translate, "ko"));
        let source = disk.read_source(&v, "ja", "ko").unwrap().unwrap();
        assert_eq!(source[0].text, "こんにちは");
        disk.write(&v, Kind::Translate, "ko", &line("안녕하세요"))
            .unwrap();

        let text = |name: &str| {
            srt::parse(&fs::read(tmp.0.join(name)).unwrap())[0]
                .text
                .clone()
        };
        assert_eq!(text("영화.srt"), "안녕하세요");
        assert_eq!(text("영화.en.srt"), "How are you?");
        assert_eq!(text("영화.ja.srt"), "こんにちは");
        for language in ["ja", "en"] {
            assert!(disk.is_done(&v, Kind::Listen, language));
        }
        assert!(disk.is_done(&v, Kind::Translate, "ko"));
        assert!(disk.is_done(&v, Kind::Translate, "en"));
        // 폴더 화면도 표시 없는 번역을 알아본다.
        fs::remove_file(tmp.0.join("영화.en.srt")).unwrap();
        let (rows, _) = disk.browse(&Place::Folder(1, "".into()), 0, "ko").unwrap();
        assert!(rows[0].translated && rows[0].source);
    }

    #[test]
    fn 말을_모르는_자막은_다시_번역해도_남는다() {
        let tmp = TempDir::new("unknown");
        let v = Video(1, "영화.mp4".into());
        fs::write(tmp.0.join("영화.mp4"), b"v").unwrap();
        fs::write(
            tmp.0.join("영화.srt"),
            "1\n00:00:00,000 --> 00:00:01,000\n¿Dónde estás?\n",
        )
        .unwrap();
        let disk = disk_with_folder(&tmp);
        for text in ["어디야?", "어디 있어?"] {
            let line = Line {
                start: 0.0,
                end: 1.0,
                text: text.into(),
            };
            disk.write(&v, Kind::Translate, "ko", &[line]).unwrap();
        }
        for from in [contract::AUTO, "es"] {
            let source = disk.read_source(&v, from, "ko").unwrap().unwrap();
            assert_eq!(source[0].text, "¿Dónde estás?");
        }
    }
}
