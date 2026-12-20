import manifest from '../../../Cargo.toml?raw';

export const repo = 'https://github.com/gladoffice/gladterm';
export const url = (path) => '/' + path;
export const version = manifest.match(/^version = "([^"]+)"/m)[1];
export const phase = manifest.match(/^release-phase = "([^"]+)"/m)[1];
export const release = repo + '/releases/tag/v' + version;
