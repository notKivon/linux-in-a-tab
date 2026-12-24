#!/bin/sh
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
mount -t proc proc /proc
mount -t sysfs sys /sys
mkdir -p /dev/pts /dev/shm
mount -t devpts -o gid=5,mode=620 devpts /dev/pts
mount -t tmpfs tmpfs /dev/shm
mount -t tmpfs tmpfs /tmp && chmod 1777 /tmp
mount -t tmpfs tmpfs /run
# Closing the browser tab is like pulling the plug, so save often.
echo 50 > /proc/sys/vm/dirty_expire_centisecs
echo 50 > /proc/sys/vm/dirty_writeback_centisecs
echo 3 > /proc/sys/kernel/printk
hostname -F /etc/hostname
ifconfig lo 127.0.0.1 up
mkdir -p /tmp/.X11-unix && chmod 1777 /tmp/.X11-unix
