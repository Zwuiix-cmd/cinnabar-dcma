set -x
adb install -r o/probe.apk; adb logcat -c
S=http://10.0.2.2:8765
adb shell am start -W -n app.cinnabar.probe/.ProbeActivity --es steps "'wait $S/post wait $S/link early $S/hold drop $S/hold drop $REAL wait $S/hold'"
for i in $(seq 1 75); do sleep 1; adb exec-out screencap -p > shots/android-$(printf %02d $i).png; L=$(adb logcat -d -s PROBE:I | grep -c RESULT); [ "$L" -ge 5 ] && break; done
sleep 4; adb shell input keyevent BACK; sleep 3
adb logcat -d -s PROBE:I | tee shots/android.txt; adb logcat -d | grep -iE 'AndroidRuntime|FATAL' | tail -30 | tee -a shots/android.txt; true
