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

function componentVersion(id: string): string {
  const components = object(
    readWorkspaceJson(RELEASE)["components"],
    `${RELEASE} components`,
  );
  const where = `${RELEASE} components.${id}`;
  const component = object(components[id], where);
  return string(component["version"], `${where}.version`);
}

function releaseFile(version: string, name: string): ReleaseFile {
  return {
    name,
    url: `${project.repository}/releases/download/v${version}/${name}`,
  };
}

export function componentRelease(id: string): ComponentRelease {
  const version = componentVersion(id);
  return {
    version,
    windowsDownload: releaseFile(
      version,
      `rikka-${id}-${version}-windows-x86_64.zip`,
    ).url,
  };
}

export function liveRelease(): LiveRelease {
  const version = componentVersion(LIVE_COMPONENT);
  const image = `rikkaos-${version}-x86_64.iso`;
  return {
    version,
    image: releaseFile(version, image),
    checksum: releaseFile(version, `${image}.sha256`),
  };
}
