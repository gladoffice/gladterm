#!/bin/bash
# Temporary: what a program can do that was started over SSH.
set -u
sw_vers
mkdir -p ~/.ssh && chmod 700 ~/.ssh
key=$RUNNER_TEMP/key
ssh-keygen -q -t ed25519 -N '' -C fixture -f "$key"
cat "$key.pub" >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys
sudo launchctl enable system/com.openssh.sshd
sudo launchctl bootstrap system /System/Library/LaunchDaemons/ssh.plist
sudo systemsetup -setremotelogin on
sleep 2
cat > "$RUNNER_TEMP/look.sh" <<'S'
echo "manager: $(launchctl managername) uid $(launchctl manageruid)"
/usr/bin/python3 - <<'P'
import ctypes
s = ctypes.CDLL("/System/Library/Frameworks/Security.framework/Security")
i, a = ctypes.c_uint32(), ctypes.c_uint32()
print("SessionGetInfo", s.SessionGetInfo(ctypes.c_uint32(0xffffffff), ctypes.byref(i), ctypes.byref(a)), "id", i.value, "attributes", hex(a.value))
P
security default-keychain
security show-keychain-info ~/Library/Keychains/login.keychain-db
security find-generic-password -s gladterm-probe -w
echo "find: $?"
security add-generic-password -U -a me -s "gladterm-probe-$1" -w secret
echo "add: $?"
S
echo '--- the job itself'
security add-generic-password -U -a me -s gladterm-probe -w fromjob; echo "add $?"
bash "$RUNNER_TEMP/look.sh" job
go() { ssh -i "$key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o BatchMode=yes localhost "$@"; }
echo '--- over ssh'
go "bash $RUNNER_TEMP/look.sh ssh"
echo '--- over ssh into the desktop session'
go "launchctl submit -l probe.gui -o $RUNNER_TEMP/submit.txt -e $RUNNER_TEMP/submit.txt -- /bin/bash $RUNNER_TEMP/look.sh submit; sleep 6; launchctl remove probe.gui"
cat "$RUNNER_TEMP/submit.txt"
cat > "$RUNNER_TEMP/probe.plist" <<P
<?xml version="1.0"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>Label</key><string>probe.plist</string><key>RunAtLoad</key><true/>
<key>ProgramArguments</key><array><string>/bin/bash</string><string>$RUNNER_TEMP/look.sh</string><string>plist</string></array>
<key>StandardOutPath</key><string>$RUNNER_TEMP/plist.txt</string><key>StandardErrorPath</key><string>$RUNNER_TEMP/plist.txt</string></dict></plist>
P
go "launchctl bootstrap gui/$(id -u) $RUNNER_TEMP/probe.plist; echo bootstrap \$?; sleep 5; launchctl bootout gui/$(id -u)/probe.plist"
cat "$RUNNER_TEMP/plist.txt"
echo '--- limits'
launchctl limit maxfiles; ulimit -n; sysctl kern.tty.ptmx_max
exit 0
