# The tools for building the Android app on the NAS (.gitea/workflows/app.yml): Java, the Android SDK and
# Flutter. There is no ready image with the Flutter the app is checked with (3.50.2, as in ci.yml), so the
# newest one there is gives Java and the Android SDK, and the Flutter wanted goes into a folder of its own
# that PATH, FLUTTER_HOME and FLUTTER_ROOT point to.
# Raise WANTED_FLUTTER together with ci.yml and release.yml.
# (Not an ARG called FLUTTER_VERSION: the image sets an ENV of that name, 3.44.0, and an ENV wins over an ARG,
# so ours was never used: 3.44.0 was loaded again, and its Dart failed `flutter pub get`. The old folder is
# removed, so nothing can run it; app.yml also checks the version before it builds.)
FROM ghcr.io/cirruslabs/flutter:3.44.0
ARG WANTED_FLUTTER=3.50.2
ENV FLUTTER_VERSION=${WANTED_FLUTTER} \
    FLUTTER_HOME=/opt/flutter-${WANTED_FLUTTER} \
    FLUTTER_ROOT=/opt/flutter-${WANTED_FLUTTER} \
    PATH=/opt/flutter-${WANTED_FLUTTER}/bin:/opt/flutter-${WANTED_FLUTTER}/bin/cache/dart-sdk/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/opt/android-sdk-linux/cmdline-tools/latest/bin:/opt/android-sdk-linux/platform-tools:/opt/android-sdk-linux/emulator
RUN rm -rf /sdks/flutter \
    && git clone --depth 1 --branch "$WANTED_FLUTTER" https://github.com/flutter/flutter.git "$FLUTTER_HOME" \
    && git config --global --add safe.directory "$FLUTTER_HOME" \
    && flutter --version \
    && flutter precache --android \
    && flutter --version | grep -q "^Flutter $WANTED_FLUTTER " \
    || { echo "Flutter $WANTED_FLUTTER is not the one that runs"; exit 1; }
