#!/bin/bash
# daemon骨架单测(host JVM零设备): javac编译+13断言
cd "$(dirname "$0")"
rm -rf /tmp/tdbuild; mkdir -p /tmp/tdbuild
javac -d /tmp/tdbuild ../TaskDaemon.java && \
javac -cp /tmp/tdbuild -d /tmp/tdbuild TaskDaemonTest.java && \
java -cp /tmp/tdbuild TaskDaemonTest
