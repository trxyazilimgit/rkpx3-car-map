# carHarita test APK derleyicisi.  -Emulator: x86_64 kitapligi da ekler.
param([switch]$Emulator)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$sdk = "$env:LOCALAPPDATA\Android\Sdk"
$bt = "$sdk\build-tools\36.1.0"
$jar = "$sdk\platforms\android-34\android.jar"
$llvm = "$env:LOCALAPPDATA\carHarita-tools\android-ndk-r25c\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:JAVA_HOME = 'C:\Program Files\Android\Android Studio\jbr'
$env:PATH = "$env:JAVA_HOME\bin;$env:PATH"
# NDK'nin .cmd sarmalayicilari tirnakli parametreleri bozuyor; clang.exe dogrudan cagrilir.
$env:CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER = "$llvm\clang.exe"
$env:CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS = '-Clink-arg=--target=armv7a-linux-androideabi19 -Clink-arg=-Wl,--no-undefined'
# Android 15+ telefonlar 16 KB bellek sayfasi kullanabilir
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$llvm\clang.exe"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = '-Clink-arg=--target=aarch64-linux-android21 -Clink-arg=-Wl,--no-undefined -Clink-arg=-Wl,-z,max-page-size=16384'
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER = "$llvm\clang.exe"
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS = '-Clink-arg=--target=x86_64-linux-android21 -Clink-arg=-Wl,--no-undefined'
$env:CARGO_TARGET_I686_LINUX_ANDROID_LINKER = "$llvm\clang.exe"
$env:CARGO_TARGET_I686_LINUX_ANDROID_RUSTFLAGS = '-Clink-arg=--target=i686-linux-android19 -Clink-arg=-Wl,--no-undefined'
# ring (TLS) kucuk C/assembly parcalari derler
foreach ($t in @(@('armv7_linux_androideabi','armv7a-linux-androideabi19'), @('aarch64_linux_android','aarch64-linux-android21'), @('x86_64_linux_android','x86_64-linux-android21'), @('i686_linux_android','i686-linux-android19'))) {
    Set-Item "env:CC_$($t[0])" "$llvm\clang.exe"; Set-Item "env:AR_$($t[0])" "$llvm\llvm-ar.exe"; Set-Item "env:CFLAGS_$($t[0])" "--target=$($t[1])"
}
function Assert-Ok($what) { if ($LASTEXITCODE -ne 0) { throw "$what basarisiz ($LASTEXITCODE)" } }

# armv7: araba (Android 4.4), arm64: guncel telefonlar
$abis = @{ 'armv7-linux-androideabi' = 'armeabi-v7a'; 'aarch64-linux-android' = 'arm64-v8a' }
if ($Emulator) { $abis['x86_64-linux-android'] = 'x86_64'; $abis['i686-linux-android'] = 'x86' } # x86: Android 4.4 emulatoru
$out = "$root\build"
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force "$out\classes", "$out\dex" | Out-Null

# cargo hedefleri tek komutta paralel derler
$targets = $abis.Keys | ForEach-Object { '--target'; $_ }
Push-Location "$root\core"
try { cargo build --release @targets; Assert-Ok 'cargo' } finally { Pop-Location }
foreach ($t in $abis.Keys) {
    $d = "$out\lib\$($abis[$t])"
    New-Item -ItemType Directory -Force $d | Out-Null
    Copy-Item "$root\core\target\$t\release\libcarharita.so" $d
}

$src = (Get-ChildItem -Recurse "$root\android\java" -Filter *.java).FullName
javac --release 8 '-Xlint:-options' -encoding UTF-8 -cp $jar -d "$out\classes" $src; Assert-Ok 'javac'
$cls = (Get-ChildItem -Recurse "$out\classes" -Filter *.class).FullName
& "$bt\d8.bat" --release --min-api 19 --lib $jar --output "$out\dex" $cls; Assert-Ok 'd8'
& "$bt\aapt2.exe" compile --dir "$root\android\res" -o "$out\res.zip"; Assert-Ok 'aapt2 compile'
& "$bt\aapt2.exe" link -o "$out\raw.apk" "$out\res.zip" -I $jar --manifest "$root\android\AndroidManifest.xml"; Assert-Ok 'aapt2'
jar -uf "$out\raw.apk" -C "$out\dex" classes.dex -C $out lib; Assert-Ok 'jar'
# aapt2 -A, Windows'ta alt klasorleri ters bolu ile yazar ve Android bulamaz. Sesler sikistirilmadan (0) eklenmeli.
jar -u0f "$out\raw.apk" -C "$root\android" assets; Assert-Ok 'jar assets'
$bytes = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$out\raw.apk"))
if (-not $bytes.Contains('assets/ses/x_basla.mp3')) { throw 'ses dosyalari pakette yok' }
& "$bt\zipalign.exe" -f 4 "$out\raw.apk" "$out\aligned.apk"; Assert-Ok 'zipalign'

# Guncellemelerin ustune kurulabilmesi icin anahtar hep ayni kalmali.
$ks = "$root\android\debug.keystore"
if (-not (Test-Path $ks)) {
    keytool -genkeypair -keystore $ks -storepass android -keypass android -alias carharita -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=carHarita Debug'; Assert-Ok 'keytool'
}
$apk = "$root\carHarita.apk"
& "$bt\apksigner.bat" sign --ks $ks --ks-pass pass:android --min-sdk-version 19 --out $apk "$out\aligned.apk"; Assert-Ok 'apksigner'
Write-Output "Hazir: $apk ($([math]::Round((Get-Item $apk).Length/1KB)) KB)"
