set -ex
BT=$ANDROID_HOME/build-tools/35.0.0; JAR=$ANDROID_HOME/platforms/android-35/android.jar
NDK=$(ls -d $ANDROID_HOME/ndk/* | tail -1)/toolchains/llvm/prebuilt/linux-x86_64/bin
rustup target add x86_64-linux-android
CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER=$NDK/x86_64-linux-android26-clang CC_x86_64_linux_android=$NDK/x86_64-linux-android26-clang cargo build --lib --target x86_64-linux-android
rm -rf o; mkdir -p o/src o/cls o/apk/lib/x86_64
cp target/x86_64-linux-android/debug/libmini.so o/apk/lib/x86_64/
sed 's/@APPLICATION_ID@/app.cinnabar.probe/' cinnabar/packaging/android/SignInWindow.java > o/src/SignInWindow.java; cp android/ProbeActivity.java o/src/
javac --release 8 -nowarn -classpath $JAR -d o/cls o/src/*.java
$BT/d8 --min-api 26 --lib $JAR --output o/apk $(find o/cls -name '*.class')
$BT/aapt2 link -o o/u.apk -I $JAR --manifest android/AndroidManifest.xml --min-sdk-version 26 --target-sdk-version 35
(cd o/apk && zip -qr ../u.apk classes.dex lib)
$BT/zipalign -f 4 o/u.apk o/a.apk
keytool -genkeypair -keystore o/k -storepass android -keypass android -alias a -keyalg RSA -validity 30 -dname CN=probe
$BT/apksigner sign --ks o/k --ks-pass pass:android --out o/probe.apk o/a.apk
