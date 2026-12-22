//! Combination tests of the show model: media, masks, the timer, patterns, a video and a
//! camera set together, in Preview and Live.
//!
//! State tests only (a few composed pixels at most, no screenshots): masks stay over
//! media and the timer, a section's Reset leaves the others, Live swaps and the
//! long-click clear work with several sections set, and no screen changes another's.

use seraphim_core::patterns::Pattern;
use seraphim_core::settings::ImageFit;
use seraphim_core::show::{Clock, ClockMode, Mask, Media, Now, Screen, Section, Show, compose};

const NOW: Now = Now {
    unix: 1_000_000,
    local_secs: 9 * 3600,
};

fn media(path: &str) -> Media {
    Media {
        path: path.to_owned(),
        fit: ImageFit::default(),
        looping: true,
        muted: true,
        position_secs: 0.0,
        paused: false,
        ..Media::picked()
    }
}

/// A picture, a video or a camera, as the Media section holds each.
fn media_kinds() -> [Media; 3] {
    [
        media(r"C:\show\slide.png"),
        media(r"C:\show\intro.mp4"),
        media(&seraphim_core::video::camera_source("USB Camera")),
    ]
}

/// Every section set, Live.
fn full(m: Media) -> Screen {
    Screen {
        pattern: None,
        media: Some(m),
        clock: Some(Clock::new(ClockMode::Minutes { secs: 300 })),
        message: "Welcome".to_owned(),
        mask: Some(Mask::Aspect { w: 1, h: 1 }),
        ..Default::default()
    }
}

fn pixel(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [buf[i + 2], buf[i + 1], buf[i]]
}

#[test]
fn masks_stay_over_media_and_the_timer() {
    let (w, h) = (64u32, 36u32);
    // Mid-grey media filling the screen, a countdown and a message over it.
    let grey = vec![0x80u8; (w * h * 4) as usize];
    for white in [false, true] {
        for m in media_kinds() {
            let mut s = full(m);
            s.mask_white = white;
            s.timer_white = true;
            let buf = compose(&s, w, h, Some(grey.clone()), NOW).expect("something shows");
            let bar = if white { [255; 3] } else { [0; 3] };
            // 1:1 in 64×36 leaves bars of 14 px at the left and right.
            for (x, y) in [(0, 0), (5, 18), (13, 35), (50, 0), (63, 18)] {
                assert_eq!(
                    pixel(&buf, w, x, y),
                    bar,
                    "the bar at {x},{y} (white {white})"
                );
            }
            // Inside the mask, the media still shows somewhere.
            assert!(
                (14..50).any(|x| pixel(&buf, w, x, 1) == [0x80; 3]),
                "media inside the mask"
            );
        }
    }
}

#[test]
fn a_pattern_covers_the_rest_but_a_blackout_covers_the_pattern() {
    let (w, h) = (32u32, 18u32);
    let mut s = full(media(r"C:\show\slide.png"));
    s.pattern = Some(Pattern::White);
    let buf = compose(&s, w, h, None, NOW).expect("a pattern draws");
    assert_eq!(
        pixel(&buf, w, 0, 0),
        [255; 3],
        "the pattern, not the mask's bar"
    );
    s.blackout = true;
    let buf = compose(&s, w, h, None, NOW).expect("black draws");
    assert!(buf.chunks_exact(4).all(|p| p[..3] == [0, 0, 0]));
}

#[test]
fn a_sections_reset_leaves_the_others() {
    for m in media_kinds() {
        let mut base = full(m);
        base.pattern = Some(Pattern::Grid);
        for x in Section::ALL {
            let mut s = base.clone();
            s.clear(x);
            assert!(!s.has(x), "{x:?} cleared");
            for other in Section::ALL.into_iter().filter(|o| *o != x) {
                assert_eq!(
                    s.has(other),
                    base.has(other),
                    "{other:?} kept by {x:?}'s Reset"
                );
            }
            assert_eq!(s.media.is_some(), x != Section::Media);
            assert_eq!(s.mask, if x == Section::Mask { None } else { base.mask });
            assert_eq!(
                s.pattern,
                if x == Section::Pattern {
                    None
                } else {
                    base.pattern
                }
            );
            assert_eq!(s.clock.is_some(), x != Section::Timer);
        }
    }
}

#[test]
fn live_swaps_with_several_sections_set() {
    let [picture, video, camera] = media_kinds();
    let mut s = full(picture.clone());
    let before = s.live();
    // All to Preview: the screen keeps showing what it did, and the sections start empty.
    s.stage_all(true);
    assert_eq!(s.live(), before, "Preview changes nothing on the screen");
    assert!(Section::ALL.iter().all(|x| !s.has(*x)));
    // The next look set up out of sight: a video, another mask, a stopwatch.
    s.media = Some(video.clone());
    s.mask = Some(Mask::Aspect { w: 16, h: 9 });
    s.clock = Some(Clock::new(ClockMode::Stopwatch));
    assert_eq!(s.live(), before, "still the old look on the screen");
    let p = s.preview();
    assert_eq!(p.media, Some(video.clone()));
    assert_eq!(p.mask, Some(Mask::Aspect { w: 16, h: 9 }));
    assert_eq!(
        p.message, "",
        "the Timer section goes whole: no message waits with the new clock"
    );
    // Media Live alone: only it changes on the screen.
    s.go_live(Section::Media);
    let now = s.live();
    assert_eq!(now.media, Some(video));
    assert_eq!(now.mask, before.mask, "the mask still shows the old one");
    assert_eq!(now.clock, before.clock);
    // Everything Live.
    s.stage_all(false);
    let now = s.live();
    assert_eq!(now.mask, Some(Mask::Aspect { w: 16, h: 9 }));
    assert_eq!(now.clock.map(|c| c.mode), Some(ClockMode::Stopwatch));
    // A camera swapped in through Preview again.
    s.to_preview(Section::Media);
    s.media = Some(camera.clone());
    assert_ne!(s.live().media, Some(camera.clone()));
    s.go_live(Section::Media);
    assert_eq!(s.live().media, Some(camera));
}

#[test]
fn the_long_click_clear_with_several_sections_set() {
    let mut s = full(media(r"C:\show\intro.mp4"));
    s.pattern = None;
    s.to_preview(Section::Media);
    s.to_preview(Section::Mask);
    s.media = Some(media(r"C:\show\slide.png"));
    s.mask = Some(Mask::Aspect { w: 4, h: 3 });
    let shows = s.live();
    s.clear_preview();
    assert_eq!(s.live(), shows, "the screen keeps what it shows");
    assert!(
        !s.has(Section::Media) && !s.has(Section::Mask),
        "nothing waits"
    );
    assert!(s.has(Section::Timer), "the Live timer stays");
    // Going Live with nothing waiting keeps the screen as it is.
    s.stage_all(false);
    assert_eq!(s.live(), shows);
}

#[test]
fn no_screen_changes_another() {
    let mut show = Show::default();
    show.update("A", |s| *s = full(media(r"C:\show\slide.png")));
    show.update("B", |s| {
        *s = full(media(&seraphim_core::video::camera_source("USB Camera")));
        s.mask_white = true;
    });
    let b = show.screen("B");
    let edits: [&dyn Fn(&mut Screen); 7] = [
        &|s| s.stage_all(true),
        &|s| s.media = Some(media(r"C:\show\intro.mp4")),
        &|s| s.go_live(Section::Media),
        &|s| s.clear(Section::Timer),
        &|s| s.clear_preview(),
        &|s| s.stage_all(false),
        &|s| s.blackout = true,
    ];
    for e in edits {
        show.update("A", e);
        assert_eq!(show.screen("B"), b, "B untouched");
    }
    show.preview_empty(["A"]);
    show.drop_previews();
    assert_eq!(show.screen("B"), b, "B untouched by A's Preview");
}
