#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
src=../src/com/gta6/ifruit
sdk=${ANDROID_HOME:-$HOME/Android/sdk}/platforms/android-${ANDROID_PLATFORM:-35}/android.jar
javac --release 11 -cp "$sdk" -d "$out" "$src"/{QrDecoder,PermissionOnboarding,LanDiscovery,LanRecovery,ForwardCodec,ForwardVideoDecoder,LiveActivityState,UsbEndpoint,ModCardSchema,HapticPattern,HapticPlayer,VoiceCommand,CockpitLayout,StoryCallOutput,StoryCallAudio,GpsPlan,GpsTiles,GpsGlyph,GpsIcons,GpsRoadPriority,GpsMapProjection,Handset,CameraMotion,PhotoTone,TouchController,PhoneViewport,OpeningWallpaper,EdgeFill,GridDetector,Config,CompanionClient,HttpWire,MessageHistory,NoticeInbox,NoticeState,PhonePrompt,PhoneSound,PhoneWeaponSensor,WsClient,PhoneSession,VolumeShutter,ClipPolicy,ClipMatch,ClipDraft,ShareBattery,ShareStats,ShareRate,ShareFrames,FruitSpring,SplitLayout}.java ./*.java \
    motion-trial/MotionTrial.java ../../scripts/benchmark/Gyro{Motion,Response,Trace}.java
for test in *Test.java; do
    java -cp "$out:$sdk" "com.gta6.ifruit.${test%.java}"
done
./transport/run.sh
