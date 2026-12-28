set -ex
rustup target add aarch64-apple-ios-sim
export IPHONEOS_DEPLOYMENT_TARGET=17.0
cargo build --lib --target aarch64-apple-ios-sim
A=o/Probe.app; mkdir -p $A
xcrun --sdk iphonesimulator clang -fobjc-arc -target arm64-apple-ios17.0-simulator ios/main.m target/aarch64-apple-ios-sim/debug/libmini.a -framework UIKit -framework Foundation -framework AuthenticationServices -o $A/Probe
cat > $A/Info.plist <<P
<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>app.cinnabar.probe</string><key>CFBundleExecutable</key><string>Probe</string><key>CFBundleName</key><string>Probe</string><key>CFBundlePackageType</key><string>APPL</string><key>UILaunchScreen</key><dict/><key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoads</key><true/></dict></dict></plist>
P
D=$(xcrun simctl list devices available -j | python3 -c 'import json,sys; d=json.load(sys.stdin)["devices"]; print([x["udid"] for k,v in d.items() if "iOS" in k for x in v if "iPhone" in x["name"]][-1])')
xcrun simctl bootstatus $D -b
xcrun simctl install $D $A
S=http://localhost:8765
(xcrun simctl launch --console $D app.cinnabar.probe wait $S/post wait $S/link early $S/hold drop $S/hold drop "$REAL" > shots/ios.txt 2>&1) & L=$!
for i in $(seq 1 60); do sleep 2; xcrun simctl io $D screenshot shots/ios-$(printf %02d $i).png >/dev/null 2>&1 || true; grep -q DONE shots/ios.txt && break; done
kill $L || true; cat shots/ios.txt
