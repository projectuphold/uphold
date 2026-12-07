param([switch]$Release)
$ErrorActionPreference = "Stop"
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "$env:LOCALAPPDATA\Android\Sdk" }
$bt = "$sdk\build-tools\36.0.0"
$androidJar = "$sdk\platforms\android-37\android.jar"
$adb = "$sdk\platform-tools\adb.exe"
$ksPath = "$env:USERPROFILE\.android\debug.keystore"
if (-not (Test-Path $ksPath)) {
    New-Item -ItemType Directory -Force -Path "$env:USERPROFILE\.android" | Out-Null
    keytool -genkeypair -v -keystore $ksPath -storepass android -alias androiddebugkey -keypass android -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US" | Out-Null
}

$apkDir = if ($Release) { "target\release\apk" } else { "target\debug\apk" }
$manifestPath = "$apkDir\AndroidManifest.xml"
$patchedDir = "target\android_manifest"
New-Item -ItemType Directory -Force -Path $patchedDir | Out-Null
$patchedManifest = "$patchedDir\AndroidManifest.xml"
$rJavaDir = "target\android_r_java"
$javaOut = "target\android_java_classes"
$dexDir = "target\android_dex"
$rawApk = "$apkDir\uphold-patched-unaligned.apk"
$finalApk = "$apkDir\uphold.apk"
$releaseApk = "$apkDir\uphold-arm64-v8a-x86_64.apk"

if (Test-Path $rJavaDir) { Remove-Item -Recurse -Force $rJavaDir }
if (Test-Path $javaOut) { Remove-Item -Recurse -Force $javaOut }
if (Test-Path $dexDir) { Remove-Item -Recurse -Force $dexDir }
New-Item -ItemType Directory -Force -Path $rJavaDir | Out-Null
New-Item -ItemType Directory -Force -Path $javaOut | Out-Null
New-Item -ItemType Directory -Force -Path $dexDir | Out-Null

$xml = Get-Content $manifestPath -Raw
$xml = $xml.Replace('android:hasCode="false"', 'android:hasCode="true"')
$xml = $xml.Replace('android:name="android.app.NativeActivity"', 'android:name="com.uphold.music.UpholdActivity"')
if (-not $xml.Contains("android:launchMode=")) {
    $xml = $xml.Replace('<activity ', '<activity android:launchMode="singleTask" ')
}

$queriesXml = '<queries><intent><action android:name="android.media.browse.MediaBrowserService"/></intent></queries>'
if (-not $xml.Contains("android.media.browse.MediaBrowserService") -or -not $xml.Contains("<queries>")) {
    $xml = $xml.Replace('<application ', "$queriesXml`n    <application ")
}

$xml = [regex]::Replace($xml, '<service[^>]*UpholdMediaService[^>]*/>', '')
$xml = [regex]::Replace($xml, '<service[^>]*UpholdMediaService[^>]*>[\s\S]*?</service>', '')

$autoAndWidgetXml = @'
        <meta-data
            android:name="com.google.android.gms.car.application"
            android:resource="@xml/automotive_app_desc" />
        <service
            android:name="com.uphold.music.UpholdMediaService"
            android:exported="true"
            android:foregroundServiceType="mediaPlayback">
            <intent-filter>
                <action android:name="android.media.browse.MediaBrowserService" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.MEDIA_BUTTON" />
            </intent-filter>
        </service>
        <receiver
            android:name="com.uphold.music.UpholdWidgetProvider"
            android:exported="true"
            android:label="UPHOLD Lyrics">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
            </intent-filter>
            <meta-data
                android:name="android.appwidget.provider"
                android:resource="@xml/uphold_widget_info" />
        </receiver>
'@

if (-not $xml.Contains("com.google.android.gms.car.application")) {
    $xml = $xml.Replace('</application>', "$autoAndWidgetXml`n    </application>")
}

[System.IO.File]::WriteAllText((Resolve-Path $patchedDir).Path + "\AndroidManifest.xml", $xml)

& "$bt\aapt.exe" package -f -m -J $rJavaDir -M $patchedManifest -S "app\res" -I $androidJar
if ($LASTEXITCODE -ne 0) { throw "aapt R.java generation failed" }

$javaSources = @(Get-ChildItem -Path "app\android_src\com\uphold\music" -Filter "*.java" | ForEach-Object { $_.FullName })
$rSources = @(Get-ChildItem -Path $rJavaDir -Recurse -Filter "*.java" | ForEach-Object { $_.FullName })
javac -encoding UTF-8 --release 11 -classpath $androidJar -d $javaOut ($javaSources + $rSources)
if ($LASTEXITCODE -ne 0) { throw "javac failed" }

$classFiles = Get-ChildItem -Path $javaOut -Recurse -Filter "*.class" | ForEach-Object { $_.FullName }
& "$bt\d8.bat" --min-api 24 --lib $androidJar --output $dexDir $classFiles
if ($LASTEXITCODE -ne 0) { throw "d8 failed" }

& "$bt\aapt.exe" package -f -M $patchedManifest -S "app\res" -I $androidJar -F $rawApk
if ($LASTEXITCODE -ne 0) { throw "aapt package failed" }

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

& "$bt\zipalign.exe" -f -p 4 $rawApk $finalApk
& "$bt\apksigner.bat" sign --ks "$env:USERPROFILE\.android\debug.keystore" --ks-pass pass:android --key-pass pass:android --ks-key-alias androiddebugkey $finalApk
& "$bt\apksigner.bat" verify $finalApk
Copy-Item -Force $finalApk $releaseApk
Write-Host "Packaged & signed: $finalApk and $releaseApk"
