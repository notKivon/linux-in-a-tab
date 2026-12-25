// Downloads Alpine packages inside Linux, straight from this computer's network.
// Usage: node tools/test-network.mjs
import net from 'node:net';
import { Network } from '../web/net.js';
import { boot, play } from './headless.mjs';

const direct = (host, port, events) => {
  const socket = net.connect({ host, port, allowHalfOpen: true });
  socket.on('connect', events.open);
  socket.on('data', (data) => events.data(new Uint8Array(data)));
  socket.on('end', events.end);
  socket.on('error', () => events.fail());
  return {
    send: (data) => socket.write(data), waiting: () => socket.writableLength,
    end: () => socket.end(), close: () => socket.destroy(), taken() {},
  };
};

const machine = await boot();
const { emu } = machine;
const network = new Network((frame) => {
  machine.fill(frame);
  emu.frame_arrived();
}, direct);
machine.onstep = () => {
  for (let n; (n = emu.frame_sent());) network.receive(machine.bytes(emu.buffer_at(), n).slice());
};
const done = 'all-' + 'done';
machine.onchunk = () => {};
await play(machine, 45, [[4, () => machine.type([
  'ping -c 1 10.0.2.2 | grep received', 'nslookup nowhere | tail -2', 'apk add figlet && figlet it works',
  'curl -sS -o /tmp/a https://dl-cdn.alpinelinux.org/alpine/v3.25/main/riscv64/APKINDEX.tar.gz',
  'tar tzf /tmp/a && ls -l /tmp/a', 'curl -sS http://10.0.2.77/ ; echo all-""done; poweroff', '',
].join('\n'))]]);
console.log(machine.serial);
network.close();
process.exit(machine.serial.includes(done) && machine.serial.includes('DESCRIPTION') ? 0 : 1);
