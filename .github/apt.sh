#!/bin/sh
# Install packages on a runner. A mirror that stops answering once held a job for
# 40 minutes.
set -eu
printf '%s\n' 'Acquire::Retries "3";' 'Acquire::http::Timeout "30";' 'Acquire::https::Timeout "30";' |
  sudo tee /etc/apt/apt.conf.d/99-timeout
sudo apt-get update
sudo apt-get install -y --no-install-recommends "$@"
