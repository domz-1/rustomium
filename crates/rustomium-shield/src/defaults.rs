//! Curated default rules for the Rustomium shield.
//!
//! The defaults intentionally cover the most common advertising, analytics,
//! and telemetry endpoints without relying on an external download.

/// Built-in network filter rules loaded by
/// [`ShieldEngine::with_defaults`](crate::ShieldEngine::with_defaults).
///
/// Rules use the supported EasyList-style anchors (`||domain^`), substring
/// path patterns, and common Facebook pixel paths.
pub const DEFAULT_BLOCK_RULES: &[&str] = &[
    // Major advertising networks.
    "||doubleclick.net^",
    "||googlesyndication.com^",
    "||googleadservices.com^",
    "||googletagservices.com^",
    "||amazon-adsystem.com^",
    "||adnxs.com^",
    "||adsrvr.org^",
    "||adroll.com^",
    "||criteo.com^",
    "||criteo.net^",
    "||taboola.com^",
    "||outbrain.com^",
    "||revcontent.com^",
    "||mgid.com^",
    "||exoclick.com^",
    "||propellerads.com^",
    "||zedo.com^",
    // Analytics, tag managers, and telemetry.
    "||google-analytics.com^",
    "||googletagmanager.com^",
    "||analytics.google.com^",
    "||facebook.net^",
    "||hotjar.com^",
    "||hotjar.io^",
    "||mixpanel.com^",
    "||segment.io^",
    "||segment.com^",
    "||scorecardresearch.com^",
    "||quantserve.com^",
    "||clarity.ms^",
    "||fullstory.com^",
    "||amplitude.com^",
    "||mc.yandex.ru^",
    "||analytics.tiktok.com^",
    "||tr.snapchat.com^",
    "||ct.pinterest.com^",
    "||bat.bing.com^",
    "||bam.nr-data.net^",
    // Common tracking script paths and Facebook pixel endpoints.
    "/analytics.js",
    "/gtag/js",
    "/pixel.gif",
    "/adsbygoogle.js",
    "/pagead/",
    "/tr?",
    "/tr/",
];

/// Built-in tracking query parameter names stripped from allowed URLs.
///
/// In addition to this list, the engine strips any parameter whose name
/// starts with `utm_`.
pub const DEFAULT_TRACKING_PARAMS: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "fbclid",
    "gclid",
    "dclid",
    "msclkid",
    "mc_cid",
    "mc_eid",
    "igshid",
    "yclid",
];
