import { object, readWorkspaceJson, string } from "./json";
import { project } from "./project";

const RELEASE = "nix/dist/release.json";

const LIVE_COMPONENT = "installer";

export interface ReleaseFile {
  readonly name: string;
  readonly url: string;
}

export interface ComponentRelease {
  readonly version: string;
  readonly windowsDownload: string;
}

export interface LiveRelease {
  readonly version: string;
  readonly image: ReleaseFile;
  readonly checksum: ReleaseFile;
}

interface Component {
  readonly where: string;
  readonly entry: Readonly<Record<string, unknown>>;
  readonly version: string;
}

function component(id: string): Component {
  const components = object(
    readWorkspaceJson(RELEASE)["components"],
    `${RELEASE} components`,
  );
  const where = `${RELEASE} components.${id}`;
  const entry = object(components[id], where);
  return {
    where,
    entry,
    version: string(entry["version"], `${where}.version`),
  };
}

function releaseFile(version: string, name: string): ReleaseFile {
  return {
    name,
    url: `${project.repository}/releases/download/v${version}/${name}`,
  };
}

export function componentRelease(id: string): ComponentRelease {
  const { where, entry, version } = component(id);
  const archive = string(entry["windows"], `${where}.windows`);
  return {
    version,
    windowsDownload: releaseFile(version, archive).url,
  };
}

export function liveRelease(): LiveRelease {
  const { version } = component(LIVE_COMPONENT);
  const image = `rikkaos-${version}-x86_64.iso`;
  return {
    version,
    image: releaseFile(version, image),
    checksum: releaseFile(version, `${image}.sha256`),
  };
}
