#!/bin/bash
set -eu
umask 077
echo 'ZMarkable  /  First connection to the stock tablet'
echo 'Connect one Paper Pro via USB. Check the host identity before accepting.'
echo 'Use the password shown on the tablet under GPLv3 Compliance.'
echo 'Terminal hides the password as you type. Press Return after entering it.'
mkdir -p -m 700 "$HOME/.ssh"
exec /usr/bin/ssh -M -T -o ControlPath=~/.ssh/zm-%C -o ConnectTimeout=10 -o StrictHostKeyChecking=ask -o ClearAllForwardings=yes -o ForwardAgent=no -o ForwardX11=no -o PubkeyAuthentication=no -o NumberOfPasswordPrompts=2 root@10.11.99.1 'echo "Connected. Return to ZMarkable Installer and click Check tablet. Leave Terminal open until done. Press Control-C to disconnect."; sleep 900'
