$ErrorActionPreference = "Stop"
$sdk = "$env:LOCALAPPDATA\Android\Sdk"
$bt = "$sdk\build-tools\36.0.0"
$androidJar = "$sdk\platforms\android-37\android.jar"
$adb = "$sdk\platform-tools\adb.exe"

$apkDir = "target\debug\apk"
$manifestPath = "$apkDir\AndroidManifest.xml"
$patchedDir = "target\android_manifest"
New-Item -ItemType Directory -Force -Path $patchedDir | Out-Null
$patchedManifest = "$patchedDir\AndroidManifest.xml"
$dexDir = "target\android_dex"
$rawApk = "$apkDir\uphold-patched-unaligned.apk"
$finalApk = "$apkDir\uphold.apk"

# 0. Compile Java sources (UpholdActivity + UpholdMediaService) into classes.dex
$javaOut = "target\android_java_classes"
New-Item -ItemType Directory -Force -Path $javaOut | Out-Null
New-Item -ItemType Directory -Force -Path $dexDir | Out-Null
javac --release 11 -classpath $androidJar -d $javaOut app\android_src\com\uphold\music\*.java
if ($LASTEXITCODE -ne 0) { throw "javac failed" }
$classFiles = Get-ChildItem -Path $javaOut -Recurse -Filter "*.class" | ForEach-Object { $_.FullName }
& "$bt\d8.bat" --min-api 24 --lib $androidJar --output $dexDir $classFiles
if ($LASTEXITCODE -ne 0) { throw "d8 failed" }

# 1. Patch AndroidManifest.xml
$xml = Get-Content $manifestPath -Raw
$xml = $xml.Replace('android:hasCode="false"', 'android:hasCode="true"')
$xml = $xml.Replace('android:name="android.app.NativeActivity"', 'android:name="com.uphold.music.UpholdActivity"')
if (-not $xml.Contains("android:launchMode=")) {
    $xml = $xml.Replace('<activity ', '<activity android:launchMode="singleTask" ')
}
$serviceTag = '<service android:name="com.uphold.music.UpholdMediaService" android:exported="false" android:foregroundServiceType="mediaPlayback"/>'
if (-not $xml.Contains("UpholdMediaService")) {
    $xml = $xml.Replace('</application>', "$serviceTag</application>")
}
[System.IO.File]::WriteAllText((Resolve-Path $patchedDir).Path + "\AndroidManifest.xml", $xml)

# 2. Package manifest + res with aapt
& "$bt\aapt.exe" package -f -M $patchedManifest -S "app\res" -I $androidJar -F $rawApk
if ($LASTEXITCODE -ne 0) { throw "aapt package failed" }

# 3. Add classes.dex and native libs (stored uncompressed for page alignment)
python -c @"
import zipfile, os
raw_apk = r'$rawApk'
dex_path = r'$dexDir\classes.dex'
lib_dir = r'$apkDir\lib'
with zipfile.ZipFile(raw_apk, 'a') as zf:
    zf.write(dex_path, 'classes.dex', compress_type=zipfile.ZIP_DEFLATED)
    for root, _, files in os.walk(lib_dir):
        for f in files:
            full = os.path.join(root, f)
            arc = os.path.relpath(full, r'$apkDir').replace('\\', '/')
            zf.write(full, arc, compress_type=zipfile.ZIP_STORED)
"@

# 4. Zipalign and sign
& "$bt\zipalign.exe" -f -p 4 $rawApk $finalApk
& "$bt\apksigner.bat" sign --ks "$env:USERPROFILE\.android\debug.keystore" --ks-pass pass:android --key-pass pass:android --ks-key-alias androiddebugkey $finalApk
& "$bt\apksigner.bat" verify $finalApk
Write-Host "Packaged & signed: $finalApk"
