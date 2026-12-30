# Synthetic player artwork QA

This optional GitHub Actions job builds a temporary debug-only copy of the Android
app, renders its actual full player, and checks screenshot pixels. It injects a
synthetic 247×247 image through the existing Coil loader, removes INTERNET from
the test manifest, disables account/service startup and turns off emulator radios.
It cannot access real tracks, logins, OAuth build configuration or the signing key.
The debug APK is not published; the artifact is only the synthetic screenshot.

The 458×1000 emulator is set to density 160. In portrait, the production card
allocates an approximately 408×408 interior after padding. The checker requires
at least 380 pixels of continuous synthetic color in the centered hero across
120 rows, so the former 247-pixel centered thumbnail fails.

On an SDK-equipped Linux host with KVM:

```sh
bash scripts/qa-artwork/run_on_hosted_runner.sh "$PWD"
```

This test is separate from signed builds. It fails clearly if no accelerated
emulator is available; local JVM measured-card tests still run without KVM.
