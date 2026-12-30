# Local Android-compatible cover theme

This bundle uses Google Material Color Utilities, Apache License 2.0, upstream revision `e7dd2e6b54aa20d9a820aa11598a020e04ff9aa1` (`typescript/`, version 0.4.0). `LICENSE` accompanies the compiled bundle and IPA. Lunavo Android's MaterialKolor 5.0.1 defaults to Material **2021**, not the desktop 2025 spec. We explicitly select 2021/phone/contrast 0 for each of the seven Android variants. `theme.ts` exports the Celebi+Score seed and all Material roles used by the app. `xorwow.ts` replaces the upstream `SeededRandom` class in `typescript/quantize/quantizer_wsmeans.ts` to match Kotlin's deterministic RNG.

To regenerate, check out the pinned upstream commit, copy `theme.ts` into `typescript/lunavo_theme.ts`, replace the final `class SeededRandom` with `xorwow.ts`, and run esbuild 0.25.12:

```
esbuild typescript/lunavo_theme.ts --bundle --minify --format=iife --global-name=LunavoMaterial --target=safari15 --legal-comments=eof --outfile=theme.js
node test_theme.cjs
```

The app executes the packaged local script using JavaScriptCore, never a web page. The unscorable/neutral artwork fallback and default brand seed are Lunavo purple #9C4DFF; the user can enable cover-derived colors or select a different accent. The theme uses Android’s 400px request size; the visible full-player cover independently upgrades to a bounded device-pixel image (1000px standard, original variant if the physical card needs more), never changing the theme twice. Cover samples and roles are local; no new media requests are needed. Native rendering uses the same box-mean/texture-size and B-spline, color flow, saturation, grain equations as Android but uses a bounded image resolution and slower cadence while moving. The whole-window transitions use Android’s soft alpha field and emphasized/cosine timing; liquid UV displacement of the old snapshot is not ported. An independent native crossfade preserves backdrop continuity even if the snapshot is unavailable. Pixel-perfect parity on real hardware is not claimed. Artwork exceeding 2048px is bounded before averaging. Source image decoding, quantizer tie-breaking and platform rendering can differ.
