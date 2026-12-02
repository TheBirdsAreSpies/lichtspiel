# Patched copies of packages

Used through `dependency_overrides` in `../pubspec.yaml`. Take a copy out again once its package has the fix.

- **flutter_inappwebview_android 1.1.3** (Apache 2.0, from pub.dev, without `example/`): `android/build.gradle`
  asks for `proguard-android-optimize.txt` instead of `proguard-android.txt`, which the Android Gradle plugin 9
  refuses ("no longer supported since it includes -dontoptimize"), so the APK did not build. Nothing else changed.
