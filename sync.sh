# sync.sh <cinnabar checkout>: copies the real sources, opening Page to a local test server.
set -e
rm -rf src/real; mkdir -p src/real src/desktop
cp -r "$1/crates/launcher-host/src/web_sign_in" src/real/
cp "$1/crates/launcher-host/src/desktop/android.rs" src/real/android_desktop.rs
echo 'impl Page { pub(crate) fn raw(authorize_url: String, redirect_uri: String) -> Self { Self { authorize_url, redirect_uri } } }' >> src/real/web_sign_in/mod.rs
