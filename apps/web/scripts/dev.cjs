const fs = require('node:fs');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { loadEnvConfig } = require('@next/env');

// The CLI chooses the server port and publishes its URL, PID, and CA path here.
function readLocalOntology() {
  const file = path.resolve(
    __dirname,
    '../../../.palantir/.ontology-discovery.json',
  );
  let discovery;
  try {
    discovery = JSON.parse(fs.readFileSync(file, 'utf8'));
    const url = new URL(discovery.url);
    if (
      !['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname) ||
      !['http:', 'https:'].includes(url.protocol) ||
      url.username ||
      url.password ||
      !Number.isInteger(discovery.pid) ||
      discovery.pid <= 0
    ) {
      throw new Error('Invalid local ontology discovery.');
    }
    process.kill(discovery.pid, 0);
    if (
      url.protocol === 'https:' &&
      (typeof discovery.caCertPath !== 'string' ||
        !fs.existsSync(discovery.caCertPath))
    ) {
      throw new Error('Missing local ontology CA certificate.');
    }
  } catch (error) {
    throw new Error(
      'Start `pnpm nx run ontology:dev` and wait until it is ready before starting the local app.',
      { cause: error },
    );
  }
  return discovery;
}

if (require.main === module) {
  loadEnvConfig(path.resolve(__dirname, '..'), true);
  if (process.env.NEXT_PUBLIC_USE_LOCAL_ONTOLOGY === 'true') {
    const discovery = readLocalOntology();
    process.env.LOCAL_ONTOLOGY_URL = discovery.url;
    if (discovery.caCertPath)
      process.env.NODE_EXTRA_CA_CERTS = discovery.caCertPath;
  }
  // ponytail: discovery is read at startup; restart Next if the ontology server changes port.
  const child = spawn(
    process.execPath,
    [require.resolve('next/dist/bin/next'), 'dev'],
    {
      stdio: 'inherit',
      env: process.env,
    },
  );
  for (const signal of ['SIGINT', 'SIGTERM'])
    process.on(signal, () => child.kill(signal));
  child.on('error', (error) => {
    console.error(error);
    process.exitCode = 1;
  });
  child.on('exit', (code) => {
    process.exitCode = code ?? 1;
  });
}

module.exports = { readLocalOntology };
