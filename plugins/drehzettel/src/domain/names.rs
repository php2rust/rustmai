//! `Enum/`: the values that the database and the forms have a name for.

/// An enum whose cases have names.
macro_rules! named {
    ($(#[$meta:meta])* $type:ident { $($case:ident = $name:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum $type {
            $($case),+
        }

        impl $type {
            pub(crate) const ALL: &'static [Self] = &[$(Self::$case),+];

            /// `$case->value`.
            pub(crate) const fn name(self) -> &'static str {
                match self {
                    $(Self::$case => $name),+
                }
            }

            /// `tryFrom($name)`.
            pub(crate) fn of(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|case| case.name() == name)
            }
        }
    };
}

named!(BreakRule {
    DeductAll = "deduct_all",
    ExcessCountsAsWork = "excess_counts_as_work",
});

named!(DayCategory {
    Workday = "workday",
    Saturday = "saturday",
    Sunday = "sunday",
    Holiday = "holiday",
});

named!(DayType {
    Workday = "workday",
    Travel = "travel",
});

named!(MailRhythm {
    Off = "off",
    Weekly = "weekly",
    Monthly = "monthly",
});

named!(
    /// A skipped mail is an automatic one for a period without entries.
    MailStatus {
        Sent = "sent",
        Failed = "failed",
        Skipped = "skipped",
    }
);

named!(MailTrigger {
    Automatic = "automatic",
    Manual = "manual",
});

named!(PayKind {
    Weekly = "weekly",
    Daily = "daily",
});

named!(PdfOption {
    Break = "break",
    Tiers = "tiers",
    Night = "night",
    Under = "under",
    Catering = "catering",
    DayType = "day_type",
    Pay = "pay",
    AllWeekdays = "all_weekdays",
    WeeklyOvertime = "weekly_overtime",
    Notes = "notes",
    SignatureLines = "signature_lines",
    SignatureImage = "signature_image",
    RoundingNote = "rounding_note",
});

named!(RoundingMode {
    Up = "up",
    Down = "down",
    Nearest = "nearest",
});

named!(ShortDays {
    Minimum = "minimum",
    Worked = "worked",
});

named!(SurchargeBasis {
    Hourly = "hourly",
    DayRate = "day_rate",
});

named!(TravelDays {
    Excluded = "excluded",
    Counted = "counted",
});

/// `ComplianceIssue`. Nothing reads one from its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComplianceIssue {
    DailyMax,
    WeeklyMax,
    RestTime,
    StaggeredShoot,
    NightCutoff,
}

impl ComplianceIssue {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::DailyMax => "daily_max",
            Self::WeeklyMax => "weekly_max",
            Self::RestTime => "rest_time",
            Self::StaggeredShoot => "staggered_shoot",
            Self::NightCutoff => "night_cutoff",
        }
    }
}

/// `Catering`: in the database it is a text.
pub(crate) const fn catering_name(has_catering: bool) -> &'static str {
    if has_catering { "yes" } else { "no" }
}
