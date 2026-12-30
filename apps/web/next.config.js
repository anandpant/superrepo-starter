//@ts-check
const path = require('path');
const { PHASE_DEVELOPMENT_SERVER } = require('next/constants');
const { readLocalOntology } = require('./scripts/dev.cjs');
const { withSeedReload } = require('./plugins/with-seed-reload');

/** @type {import('next').NextConfig} */
const nextConfig = {
  // Static export: host it anywhere (Vercel, a bucket, Kubernetes, Foundry).
  output: 'export',
  trailingSlash: true,
  images: { unoptimized: true },
  outputFileTracingRoot: path.join(__dirname, '../..'),
  // Type errors are the guardrail here (`nx run web:typecheck`); no ESLint.
  eslint: { ignoreDuringBuilds: true },
  transpilePackages: ['@ontology/sdk', '@osdk/client', '@osdk/react'],
  webpack: (config) => {
    config.resolve.alias = {
      ...config.resolve.alias,
      '@ontology/sdk': path.resolve(
        __dirname,
        '../../ontology/osdk-output/ontology/esm',
      ),
    };
    return config;
  },
};

/**
 * One switch picks the ontology: NEXT_PUBLIC_USE_LOCAL_ONTOLOGY=true proxies
 * /api to the local ontology the Foundry CLI serves, and reloads the page when
 * seed data changes. Production builds always use the deployed ontology.
 *
 * @param {string} phase
 * @returns {import('next').NextConfig}
 */
module.exports = (phase) => {
  const config = { ...nextConfig };
  if (phase !== PHASE_DEVELOPMENT_SERVER) return config;
  // Development must not overwrite a concurrently generated production build.
  config.distDir = '.next-dev';
  if (process.env.NEXT_PUBLIC_USE_LOCAL_ONTOLOGY !== 'true') return config;
  const { url } = readLocalOntology();
  delete config.output;
  config.rewrites = async () => [
    { source: '/api/:path*', destination: `${url}/api/:path*` },
  ];
  return withSeedReload(config);
};
