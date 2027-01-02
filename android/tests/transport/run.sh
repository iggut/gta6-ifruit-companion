#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
sdk="${ANDROID_HOME:-$HOME/Android/sdk}/platforms/android-${ANDROID_PLATFORM:-35}/android.jar"
tmp=$(mktemp -d)
trap 'find "$tmp" -delete' EXIT
javac --release 11 -classpath "$sdk" -d "$tmp" \
  src/com/gta6/ifruit/{Handset,CompanionClient,MjpegStream,ForwardCodec,ForwardVideoDecoder,SourceCopy,ClipQueue,ClipPolicy,HttpWire,ShareStats,ShareWire,ShareDatagram,ShareTransport,PhoneSession,PhonePrompt,PhoneSound,WsClient}.java tests/transport/TransportTest.java
keytool -genkeypair -alias test -keystore "$tmp/test.p12" -storepass changeit \
  -keyalg EC -dname CN=localhost -ext SAN=DNS:localhost,IP:127.0.0.2 -validity 1
java -ea -Djava.net.preferIPv4Stack=true -classpath "$tmp:$sdk" \
  -Djavax.net.ssl.keyStore="$tmp/test.p12" -Djavax.net.ssl.keyStorePassword=changeit \
  -Djavax.net.ssl.trustStore="$tmp/test.p12" -Djavax.net.ssl.trustStorePassword=changeit \
  com.gta6.ifruit.TransportTest
