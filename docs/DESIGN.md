# Wesley design system: the Apple-level bar

UX is a first-priority principle, so tokens are defined once and used
everywhere. The visual identity comes from the logo: a violet-to-indigo
ribbon with an orange spark.

## Color

| Token | Value | Use |
|---|---|---|
| primary | #7C3AED | primary actions, active states |
| primary-deep | #4F46E5 | gradient end, pressed states |
| spark | #F97316 | the single accent; live indicator, focus ring only |
| surface | #FFFFFF / #0F0F14 | light / dark surface |
| text | #17171C / #F4F4F7 | light / dark body text |
| danger | #DC2626 | deny affordances, blocked-privacy states |

Dark mode is the default; the theme is derived from the logo palette,
not Android's stock Material colors.

## Type (Google Sans family)

| Token | Size/Line | Weight | Use |
|---|---|---|---|
| display | 32/38 | 600 | home greeting, session state |
| title | 22/28 | 600 | screen headers |
| body | 16/24 | 400 | default text |
| caption | 13/18 | 400 | metadata, hints |

## Spacing and shape

8pt grid only: 4, 8, 16, 24, 32. Corner radii: 28dp cards, 16dp
controls, 100dp chips. Elevation: shadows only on overlays; surfaces
use tonal contrast, never stacked shadows.

## Motion

150ms (state, taps), 250ms (cards, sheets), 400ms (screen transitions).
Springs with damping 0.9, no bounce. Everything honors the system
reduce-motion setting: motion becomes opacity fades.

## Haptics

Light tick on approve, double tick on deny, medium thud when the
privacy gate blocks something. Never on scroll.

## Voice-first layout

One primary action per screen. The home screen is the session ring:
tap to talk, the ring states the session state with color and motion,
and the privacy indicator lives at its base.
