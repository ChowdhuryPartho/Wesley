//! Performance floor for the privacy gate: the hot paths that run on
//! every captured frame must stay cheap. CI compiles these; regressions
//! show up as budget jumps in review.
use criterion::{black_box, criterion_group, criterion_main, Criterion};
use wesley_privacy::{normalize_token, scrub_text, FrameRequest, PrivacyGate, PrivacyMode};

fn make_gate() -> PrivacyGate {
    let mut g = PrivacyGate::new(PrivacyMode::Cloud);
    g.add_always_allow("com.wesley.launcher");
    g
}

fn bench_normalize_token(c: &mut Criterion) {
    c.bench_function("normalize_token/homoglyph_mix", |b| {
        b.iter(|| normalize_token(black_box("bk\u{0430}sh \u{200B}pay \u{202E}resu")))
    });
}

fn bench_scrub_text(c: &mut Criterion) {
    let text = "meeting with Rafi at 6, send 01712345678 the report, card 4111 1111 1111 1111";
    c.bench_function("scrub_text/mixed_pii", |b| {
        b.iter(|| scrub_text(black_box(text)))
    });
}

fn bench_decide_allow(c: &mut Criterion) {
    let g = make_gate();
    let req = FrameRequest {
        foreground_app: "com.example.notes",
        window_label: None,
        has_password_field: false,
        looks_like_otp: false,
    };
    c.bench_function("decide/allow", |b| b.iter(|| g.decide(black_box(&req))));
}

fn bench_decide_protected(c: &mut Criterion) {
    let g = make_gate();
    let req = FrameRequest {
        foreground_app: "com.facebook.katana",
        window_label: Some("bKash Pay"),
        has_password_field: false,
        looks_like_otp: false,
    };
    c.bench_function("decide/protected", |b| b.iter(|| g.decide(black_box(&req))));
}

criterion_group!(
    benches,
    bench_normalize_token,
    bench_scrub_text,
    bench_decide_allow,
    bench_decide_protected
);
criterion_main!(benches);
