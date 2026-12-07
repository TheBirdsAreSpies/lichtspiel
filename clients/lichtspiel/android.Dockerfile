# The tools for building the Android app on the NAS (.gitea/workflows/app.yml): Java, the Android SDK and
# Flutter. There is no ready image with the Flutter the app is checked with (3.50.2, as in ci.yml), so the
# newest one there is gives Java and the Android SDK, and the Flutter wanted goes into a folder of its own
# that PATH, FLUTTER_HOME and FLUTTER_ROOT point to.
# Raise FLUTTER_VERSION together with ci.yml and release.yml.
# (Swapping the image's own /sdks/flutter in place did not hold on the NAS: twice the build said the new
# Flutter and the APK step still ran the image's 3.44.0, whose Dart failed `flutter pub get`. The old
# folder is removed, so nothing can run it; app.yml also checks the version before it builds.)
FROM ghcr.io/cirruslabs/flutter:3.44.0
ARG FLUTTER_VERSION=3.50.2
ENV FLUTTER_VERSION=${FLUTTER_VERSION} \
    FLUTTER_HOME=/opt/flutter-${FLUTTER_VERSION} \
    FLUTTER_ROOT=/opt/flutter-${FLUTTER_VERSION} \
    PATH=/opt/flutter-${FLUTTER_VERSION}/bin:/opt/flutter-${FLUTTER_VERSION}/bin/cache/dart-sdk/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/opt/android-sdk-linux/cmdline-tools/latest/bin:/opt/android-sdk-linux/platform-tools:/opt/android-sdk-linux/emulator
RUN rm -rf /sdks/flutter \
    && git clone --depth 1 --branch "$FLUTTER_VERSION" https://github.com/flutter/flutter.git "$FLUTTER_HOME" \
    && git config --global --add safe.directory "$FLUTTER_HOME" \
    && flutter --version \
    && flutter precache --android \
    && flutter --version | grep -q "^Flutter $FLUTTER_VERSION " \
    || { echo "Flutter $FLUTTER_VERSION is not the one that runs"; exit 1; }
