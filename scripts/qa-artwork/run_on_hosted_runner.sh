#!/bin/bash
set -eu
if [[ ! -c /dev/kvm ]];then echo 'Hardware accelerated Android runner required; no /dev/kvm';exit 1;fi
REPO="${1:?repository root}";QA="$(cd "$(dirname "$0")" && pwd)"; WORK="${RUNNER_TEMP:-/tmp}/lunavo-artwork-qa-$RANDOM"; mkdir -p "$WORK"
SDK="${ANDROID_HOME:-/usr/local/lib/android/sdk}"; export ANDROID_HOME="$SDK" ANDROID_AVD_HOME="$WORK/avd" ANDROID_USER_HOME="$WORK/android-home"; mkdir -p "$ANDROID_AVD_HOME" "$ANDROID_USER_HOME"
if [[ ! -w /dev/kvm ]];then sudo chmod a+rw /dev/kvm;fi
manager="$SDK/cmdline-tools/latest/bin/sdkmanager"
if [[ ! -x "$manager" ]];then manager=$(find "$SDK/cmdline-tools" -type f -path '*/bin/sdkmanager' | sort -V | tail -1);fi
[[ -x "$manager" ]] || { echo 'Android sdkmanager unavailable';exit 1; }
avdm="$(dirname "$manager")/avdmanager"; adb="$SDK/platform-tools/adb"
yes | "$manager" --install 'emulator' 'system-images;android-33;default;x86_64' 'platforms;android-37.0' 'build-tools;36.0.0' 'platform-tools'
"$SDK/emulator/emulator" -accel-check
python3 "$QA/prepare_harness.py" "$REPO/android" "$WORK/android"
for k in LUNAVO_YM_CLIENT_ID LUNAVO_YM_CLIENT_SECRET LUNAVO_YM_CLIENT LUNAVO_YM_SIGN_CLIENT LUNAVO_YM_SIGN_KEY LUNAVO_YM_LYRICS_SIGN_KEY;do unset "$k";done
(cd "$WORK/android"; ./gradlew --no-daemon --no-build-cache --no-configuration-cache :app:assembleDebug)
APK="$WORK/android/app/build/outputs/apk/debug/app-debug.apk"
if "$SDK/build-tools/36.0.0/aapt" dump permissions "$APK" | grep -q 'android.permission.INTERNET';then echo 'Refusing harness with INTERNET';exit 1;fi
printf 'no\n' | "$avdm" create avd --name lunavo_qa --package 'system-images;android-33;default;x86_64' --device 'pixel_2'
"$SDK/emulator/emulator" -avd lunavo_qa -no-window -no-snapshot -no-boot-anim -no-audio -no-metrics -gpu swiftshader -accel on -port 5560 > "$WORK/emulator.log" 2>&1 &
EPID=$!; trap 'kill "$EPID" 2>/dev/null || true' EXIT
A=("$adb" -s emulator-5560)
ready=no; for i in $(seq 1 60);do if timeout 4 "${A[@]}" shell getprop sys.boot_completed 2>/dev/null | grep -qw 1;then ready=yes;break;fi; sleep 3;done
[[ $ready == yes ]] || { echo 'Emulator boot timeout';tail -25 "$WORK/emulator.log";exit 1; }
"${A[@]}" shell cmd connectivity airplane-mode enable
"${A[@]}" shell svc wifi disable
"${A[@]}" shell svc data disable
"${A[@]}" shell wm size 458x1000
"${A[@]}" shell wm density 160
"${A[@]}" shell settings put system font_scale 1.0
"${A[@]}" shell input keyevent KEYCODE_WAKEUP
"${A[@]}" shell wm dismiss-keyguard || true
"${A[@]}" install "$APK"
"${A[@]}" shell am start -W -n app.lunavo.android.artworkqa/app.lunavo.android.ArtworkQaActivity
sleep 6
"${A[@]}" exec-out screencap -p > "$WORK/artwork-qa.png"
printf 'Synthetic screenshot at %s\n' "$WORK/artwork-qa.png"
python3 "$QA/check_screenshot.py" "$WORK/artwork-qa.png"
if [[ -n "${ARTWORK_QA_OUTPUT:-}" ]];then mkdir -p "$(dirname "$ARTWORK_QA_OUTPUT")"; cp "$WORK/artwork-qa.png" "$ARTWORK_QA_OUTPUT";fi

# Validate the actual lyrics view in both display modes, using a local source and no audio.
for mode in sync plain; do
  "${A[@]}" shell am force-stop app.lunavo.android.artworkqa
  "${A[@]}" shell am start -W -n app.lunavo.android.artworkqa/app.lunavo.android.ArtworkQaActivity --es fixture "$mode"
  found=no
  for i in $(seq 1 20); do
    # UiTestAutomationBridge may return a transient null root during entry animation.
    # A unique path also rules out reading yesterday's or another scene's successful dump.
    xml="/sdcard/lunavo-qa-$mode-$i.xml"
    if "${A[@]}" shell uiautomator dump "$xml" >/dev/null 2>&1 &&
       "${A[@]}" shell cat "$xml" > "$WORK/$mode.xml" &&
       python3 - "$mode" "$WORK/$mode.xml" <<'PY_CHECK'
import sys, xml.etree.ElementTree as ET
mode, path = sys.argv[1:]
nodes = list(ET.parse(path).getroot().iter("node"))
texts = {n.get("text") for n in nodes}
if mode == "plain":
    assert "Первая тестовая строка" in texts
else:
    current = "Длинная тестовая строка для проверки корректного переноса"
    assert any(n.get("text") == current and (n.get("checked") == "true" or n.get("selected") == "true") for n in nodes)
    assert "Спокойное начертание" in texts and "Строка для прокрутки" in texts
PY_CHECK
    then found=yes; break; fi
    sleep 1
  done
  [[ $found == yes ]] || { echo "Native $mode lyrics did not load"; exit 1; }
  "${A[@]}" exec-out screencap -p > "$WORK/$mode.png"
  if [[ -n "${ARTWORK_QA_OUTPUT:-}" ]];then cp "$WORK/$mode.png" "${ARTWORK_QA_OUTPUT%.png}-$mode.png";fi
done
