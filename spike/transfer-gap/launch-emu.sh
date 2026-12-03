#!/bin/bash
export ANDROID_AVD_HOME=/media/yan/mofanx/mofanx/devtools/Android/avd-home
rm -f /media/yan/mofanx/mofanx/devtools/Android/avd-home/AndroidWorldAvd.avd/*.lock
exec /home/yan/Android/Sdk/emulator/emulator -avd AndroidWorldAvd -no-snapshot -grpc 8554 -no-window -no-audio -gpu swiftshader_indirect -cores 8 -memory 4096
