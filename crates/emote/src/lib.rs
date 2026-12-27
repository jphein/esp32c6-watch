//! The expression face's model (#10). Nothing here draws: it is the vocabulary, the glyph table and
//! the state machine that decides which emotion the face shows, so each rule has a host test.
//!
//! - [`Emotion`]: the vendor's 21-emotion vocabulary (docs/vendor-firmware-analysis.md §7.3), parsed
//!   from the cloud `llm.emotion` string.
//! - [`Emotion::glyph`]: one noto-emoji codepoint per emotion. The table is this slice's mapping
//!   choice (the vendor's own table ships in a fetched asset and is not vendored here); the tests pin
//!   its shape (distinct, in the face blocks), not how it looks on the panel.
//! - [`VoicePhase`]: the voice overlay's `voice-state` ints (ui/slint/voice.slint) and the face each
//!   phase shows by default.
//! - [`Face`]: phase + a cloud emotion held for [`HOLD_MS`] + the idle fall-asleep after
//!   [`SLEEP_MS`], all as a pure function of the times it is given (no clock inside).
#![no_std]

macro_rules! emotions {
    ($($variant:ident => $name:literal, $glyph:literal;)+) => {
        /// One of the vendor's expression-face emotions.
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub enum Emotion { $($variant),+ }
        /// Every emotion, in vocabulary order.
        pub const ALL: [Emotion; [$(Emotion::$variant),+].len()] = [$(Emotion::$variant),+];
        impl Emotion {
            /// The canonical lowercase name the cloud sends.
            pub const fn name(self) -> &'static str { match self { $(Emotion::$variant => $name),+ } }
            /// The noto-emoji codepoint this emotion renders as.
            pub const fn glyph(self) -> char { match self { $(Emotion::$variant => $glyph),+ } }
        }
    };
}

emotions! {
    Neutral => "neutral", '\u{1F636}';
    Happy => "happy", '\u{1F642}';
    Laughing => "laughing", '\u{1F606}';
    Funny => "funny", '\u{1F602}';
    Sad => "sad", '\u{1F614}';
    Angry => "angry", '\u{1F620}';
    Crying => "crying", '\u{1F62D}';
    Loving => "loving", '\u{1F60D}';
    Embarrassed => "embarrassed", '\u{1F633}';
    Surprised => "surprised", '\u{1F632}';
    Shocked => "shocked", '\u{1F631}';
    Thinking => "thinking", '\u{1F914}';
    Winking => "winking", '\u{1F609}';
    Cool => "cool", '\u{1F60E}';
    Relaxed => "relaxed", '\u{1F60C}';
    Delicious => "delicious", '\u{1F924}';
    Kissy => "kissy", '\u{1F618}';
    Confident => "confident", '\u{1F60F}';
    Sleepy => "sleepy", '\u{1F634}';
    Silly => "silly", '\u{1F61C}';
    Confused => "confused", '\u{1F644}';
}

impl Emotion {
    /// The emotion a cloud string names: ASCII case and surrounding whitespace are ignored; anything
    /// that is not in the vocabulary is `None` (the caller keeps what it shows).
    pub fn parse(s: &str) -> Option<Emotion> {
        let s = s.trim();
        ALL.iter().copied().find(|e| e.name().eq_ignore_ascii_case(s))
    }
}

/// How many eye kinds the component draws.
pub const EYE_KINDS: usize = 6;
/// Mouth curve runs -MOUTH_MAX (deepest frown) to MOUTH_MAX (widest smile); 0 is a flat line.
pub const MOUTH_MAX: i8 = 3;
/// Mouth opening: 0 closed, 1 a little, OPEN_MAX wide.
pub const OPEN_MAX: u8 = 2;
/// Brow slope runs -BROW_MAX (inner ends up, sad) to BROW_MAX (inner ends down, angry); 0 is no brow.
pub const BROW_MAX: i8 = 2;

/// The eye shapes the component draws. `id()` is the number the Slint side switches on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Eyes {
    #[default]
    Dot,
    ArcUp,
    ArcDown,
    Wide,
    Wink,
    Flat,
}

impl Eyes {
    pub const fn id(self) -> i32 {
        match self {
            Eyes::Dot => 0,
            Eyes::ArcUp => 1,
            Eyes::ArcDown => 2,
            Eyes::Wide => 3,
            Eyes::Wink => 4,
            Eyes::Flat => 5,
        }
    }
}

/// What the component is told to draw for one emotion: small integers, so the Slint side does no
/// arithmetic beyond whole-number scaling and the table is checked here on the host.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub struct FaceParams {
    pub eyes: Eyes,
    pub mouth: i8,
    pub open: u8,
    pub brow: i8,
    pub blush: bool,
    pub tear: bool,
}

const fn fp(eyes: Eyes, mouth: i8, open: u8, brow: i8, blush: bool, tear: bool) -> FaceParams {
    FaceParams { eyes, mouth, open, brow, blush, tear }
}

impl Emotion {
    /// The drawing parameters for this emotion. These are this slice's design choices (nothing
    /// vendored sets them); the tests pin that the 21 differ and which cue each carries.
    pub const fn params(self) -> FaceParams {
        use Eyes::*;
        match self {
            Emotion::Neutral => fp(Dot, 0, 0, 0, false, false),
            Emotion::Happy => fp(ArcUp, 2, 0, 0, false, false),
            Emotion::Laughing => fp(ArcUp, 3, 2, 0, false, false),
            Emotion::Funny => fp(ArcUp, 2, 1, 0, false, true),
            Emotion::Sad => fp(Dot, -2, 0, -1, false, false),
            Emotion::Angry => fp(Dot, -2, 0, 2, false, false),
            Emotion::Crying => fp(Dot, -2, 1, -2, false, true),
            Emotion::Loving => fp(ArcUp, 2, 0, 0, true, false),
            Emotion::Embarrassed => fp(Dot, 1, 0, -1, true, false),
            Emotion::Surprised => fp(Wide, 0, 1, 0, false, false),
            Emotion::Shocked => fp(Wide, 0, 2, -2, false, false),
            Emotion::Thinking => fp(Dot, -1, 0, 1, false, false),
            Emotion::Winking => fp(Wink, 2, 0, 0, false, false),
            Emotion::Cool => fp(Flat, 1, 0, 0, false, false),
            Emotion::Relaxed => fp(ArcDown, 1, 0, 0, false, false),
            Emotion::Delicious => fp(ArcUp, 3, 0, 0, false, false),
            Emotion::Kissy => fp(ArcUp, 0, 1, 0, true, false),
            Emotion::Confident => fp(Flat, 2, 0, 1, false, false),
            Emotion::Sleepy => fp(ArcDown, 0, 0, 0, false, false),
            Emotion::Silly => fp(Wink, 3, 2, 0, false, false),
            Emotion::Confused => fp(Dot, -1, 0, -1, false, false),
        }
    }
}

/// The voice overlay's phases, numbered as `voice-state` in ui/slint/voice.slint.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum VoicePhase {
    Idle,
    Listening,
    Sending,
    Result,
    Error,
    Connecting,
}

impl VoicePhase {
    /// `voice-state`: 0 idle · 1 listening · 2 sending · 3 result · 4 error · 5 connecting.
    pub const fn from_state(n: i32) -> Option<VoicePhase> {
        Some(match n {
            0 => VoicePhase::Idle,
            1 => VoicePhase::Listening,
            2 => VoicePhase::Sending,
            3 => VoicePhase::Result,
            4 => VoicePhase::Error,
            5 => VoicePhase::Connecting,
            _ => return None,
        })
    }

    /// The face this phase shows until the cloud says otherwise.
    pub const fn emotion(self) -> Emotion {
        match self {
            VoicePhase::Idle | VoicePhase::Listening => Emotion::Neutral,
            VoicePhase::Sending | VoicePhase::Connecting => Emotion::Thinking,
            VoicePhase::Result => Emotion::Happy,
            VoicePhase::Error => Emotion::Confused,
        }
    }
}

/// How long a cloud emotion is shown before the face returns to its phase's own.
pub const HOLD_MS: u64 = 8_000;
/// How long the face must sit idle, with no activity, before it falls asleep.
pub const SLEEP_MS: u64 = 60_000;

/// The face's state. Every method takes the current time in milliseconds (any monotonic clock).
#[derive(Clone, Copy, Debug)]
pub struct Face {
    phase: VoicePhase,
    /// Start of the current idle stretch (the last phase change or activity).
    idle_since: u64,
    /// A cloud emotion and the time it stops being shown.
    held: Option<(Emotion, u64)>,
}

impl Face {
    pub const fn new(now: u64) -> Self {
        Face { phase: VoicePhase::Idle, idle_since: now, held: None }
    }

    /// The voice phase changed (or was reported again). A new phase drops the cloud emotion and
    /// restarts the idle stretch; the same phase again changes nothing.
    pub fn on_phase(&mut self, p: VoicePhase, now: u64) {
        if p != self.phase {
            self.phase = p;
            self.held = None;
            self.idle_since = now;
        }
    }

    /// The cloud sent an emotion. An unknown name changes nothing.
    pub fn on_emotion(&mut self, name: &str, now: u64) {
        if let Some(e) = Emotion::parse(name) {
            self.held = Some((e, now.saturating_add(HOLD_MS)));
        }
    }

    /// The person touched the watch or something else happened: restart the sleep timer.
    pub fn on_activity(&mut self, now: u64) {
        self.idle_since = now;
    }

    /// The emotion to show at `now`: a held cloud emotion, else asleep (idle for [`SLEEP_MS`]), else
    /// the phase's own face.
    pub fn tick(&self, now: u64) -> Emotion {
        if let Some((e, until)) = self.held {
            if now < until {
                return e;
            }
        }
        if self.phase == VoicePhase::Idle && now.saturating_sub(self.idle_since) >= SLEEP_MS {
            return Emotion::Sleepy;
        }
        self.phase.emotion()
    }
}
