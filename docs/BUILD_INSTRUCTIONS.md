# Build & Packaging Instructions

## Prerequisites

- **Rust**: 1.80+ with `rustup`
- **Node.js**: 20+ and `npm`
- **Android SDK / JDK**: JDK 17+, Android SDK Platforms 35, Build-Tools 34/35
- **Linux Cross-Compilation to Windows (optional if not on Windows)**: `nsis`, `lld`, `llvm`, `clang`, `rustup target add x86_64-pc-windows-msvc`, `cargo install --locked cargo-xwin`

---

## 1. Run Core Tests & Contract Verification

```bash
# Workspace Rust unit & integration tests
cargo test --workspace

# Cross-language contract parity & CPS isolation static verification
python3 tests/contract/verify_contracts.py
```

---

## 2. Build Windows Desktop (.exe & NSIS Installer)

### On Windows natively:
```bash
cd apps/desktop
npm install
npm run tauri build
```

### Cross-compiling Windows x64 from Linux:
```bash
cd apps/desktop
npm install
XWIN_CACHE_DIR="$HOME/.cache/xwin" npm run tauri build -- --runner cargo-xwin --target x86_64-pc-windows-msvc
```

Outputs:
- Standalone executable: `apps/desktop/src-tauri/target/x86_64-pc-windows-msvc/release/jabaz-queue-joiner.exe`
- Windows NSIS installer: `apps/desktop/src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/JABAZ Queue Joiner_1.0.0_x64-setup.exe`

---

## 3. Build & Test Android Mobile (.apk)

### Run JVM & Robolectric Unit Tests:
```bash
cd apps/android
./gradlew testDebugUnitTest
```

### Build Debug APK:
```bash
cd apps/android
./gradlew assembleDebug
```
Output: `apps/android/app/build/outputs/apk/debug/app-debug.apk`

### Build Signed Release APK (Zero Secrets in Source Code):
Provide signing properties either via environment variables OR a gitignored `apps/android/keystore.properties` file:

```bash
export JABAZ_KEYSTORE_PATH="/path/to/your-release.jks"
export JABAZ_KEYSTORE_PASSWORD="***"
export JABAZ_KEY_ALIAS="jabaz-release"
export JABAZ_KEY_PASSWORD="***"

cd apps/android
./gradlew assembleRelease
```
Output: `apps/android/app/build/outputs/apk/release/app-release.apk`

---

## 4. Build All Artifacts Script

Run `./scripts/build-all.sh` from the repository root to execute tests, build the Windows EXE & NSIS installer, build the Android APK, and stage outputs into `dist/`.
