/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  EventDispatcher: "resource://gre/modules/Messaging.sys.mjs",
  RecordingUtils: "resource://devtools/shared/performance-new/recording-utils.sys.mjs",
});

ChromeUtils.defineLazyGetter(lazy, "require", () => {
  const { require } = ChromeUtils.importESModule("resource://devtools/shared/loader/Loader.sys.mjs", {
    global: "devtools",
  });
  return require;
});

ChromeUtils.defineLazyGetter(lazy, "toolboxRequire", () => {
  const { require } = ChromeUtils.importESModule("resource://devtools/shared/loader/Loader.sys.mjs");
  return require;
});

const EVENTS = ["Rikka:DevTools:Connect", "Rikka:DevTools:Send", "Rikka:DevTools:Disconnect"];

const TOOLS_ACTOR = "rikkaToolsActor";

const WORKERS = {
  prettyPrint: "resource://devtools/client/debugger/dist/pretty-print-worker.js",
  parser: "resource://devtools/client/debugger/dist/parser-worker.js",
  search: "resource://devtools/client/debugger/dist/search-worker.js",
  sourceMap: "resource://devtools/client/shared/source-map-loader/worker.js",
};

function plainFrame(frame) {
  return {
    functionDisplayName: frame.functionDisplayName ?? null,
    source: frame.source ?? "",
    line: frame.line ?? 0,
    column: frame.column ?? 0,
  };
}

function plain(value) {
  if (value === null || typeof value !== "object") {
    return value;
  }
  if (Array.isArray(value)) {
    return value.map(plain);
  }
  if (ChromeUtils.getClassName(value) === "SavedFrame") {
    return plainFrame(value);
  }
  return Object.fromEntries(Object.entries(value).map(([key, entry]) => [key, plain(entry)]));
}

function toolsActorClass() {
  const { Actor } = lazy.require("devtools/shared/protocol/Actor");
  const { HeapAnalysesClient } = lazy.toolboxRequire("devtools/shared/heapsnapshot/HeapAnalysesClient");
  const HeapSnapshotFileUtils = lazy.toolboxRequire("devtools/shared/heapsnapshot/HeapSnapshotFileUtils");
  const { WorkerDispatcher } = lazy.toolboxRequire("devtools/client/shared/worker-utils");

  function pathOf(packet, field = "path") {
    const path = packet[field];
    if (typeof path !== "string" || !PathUtils.isAbsolute(path)) {
      throw new Error(`${field} must be an absolute path`);
    }
    return path;
  }

  return class RikkaToolsActor extends Actor {
    #client = null;
    #workers = new Map();

    constructor(conn) {
      super(conn, { typeName: TOOLS_ACTOR, methods: [] });
      this.requestTypes = {
        workerTask: packet => this.#workerTask(packet),
        captureProfile: () => this.#captureProfile(),
        snapshotPath: packet => this.#snapshotPath(packet),
        readHeapSnapshot: packet => this.#read(packet),
        deleteHeapSnapshot: packet => this.#delete(packet),
        getCreationTime: packet => this.#creationTime(packet),
        takeCensus: packet => this.#census(packet),
        takeCensusDiff: packet => this.#censusDiff(packet),
        getCensusIndividuals: packet => this.#individuals(packet),
        computeDominatorTree: packet => this.#computeDominatorTree(packet),
        getDominatorTree: packet => this.#dominatorTree(packet),
        getImmediatelyDominated: packet => this.#immediatelyDominated(packet),
      };
    }

    get #analyses() {
      this.#client ??= new HeapAnalysesClient();
      return this.#client;
    }

    destroy() {
      this.#client?.destroy();
      this.#client = null;
      for (const worker of this.#workers.values()) {
        worker.stop();
      }
      this.#workers.clear();
      super.destroy();
    }

    async #captureProfile() {
      const { profileCaptureResult } = await lazy.RecordingUtils.getProfileDataAsGzippedArrayBufferThenStop();
      if (profileCaptureResult.type === "ERROR") {
        throw profileCaptureResult.error;
      }
      return { gzipped: new Uint8Array(profileCaptureResult.profile).toBase64() };
    }

    async #workerTask(packet) {
      const url = Object.hasOwn(WORKERS, packet.worker) ? WORKERS[packet.worker] : null;
      if (!url) {
        throw new Error("worker must be prettyPrint, parser, search or sourceMap");
      }
      if (typeof packet.task !== "string" || !/^\w+$/.test(packet.task)) {
        throw new Error("task must name a worker task");
      }
      if (!Array.isArray(packet.args)) {
        throw new Error("args must be an array");
      }
      let worker = this.#workers.get(packet.worker);
      if (!worker) {
        worker = new WorkerDispatcher(url);
        this.#workers.set(packet.worker, worker);
      }
      return { result: plain((await worker.invoke(packet.task, ...packet.args)) ?? null) };
    }

    #snapshotPath(packet) {
      if (typeof packet.snapshotId !== "string" || !/^[\w.-]+$/.test(packet.snapshotId)) {
        throw new Error("snapshotId must be a snapshot file id");
      }
      return { path: HeapSnapshotFileUtils.getHeapSnapshotTempFilePath(packet.snapshotId) };
    }

    async #read(packet) {
      await this.#analyses.readHeapSnapshot(pathOf(packet));
      return {};
    }

    async #delete(packet) {
      await this.#analyses.deleteHeapSnapshot(pathOf(packet));
      return {};
    }

    async #creationTime(packet) {
      return { time: (await this.#analyses.getCreationTime(pathOf(packet))) ?? null };
    }

    #requestOptions(packet) {
      return {
        asTreeNode: !packet.inverted,
        asInvertedTreeNode: !!packet.inverted,
        filter: typeof packet.filter === "string" && packet.filter ? packet.filter : null,
      };
    }

    async #census(packet) {
      const { report } = await this.#analyses.takeCensus(
        pathOf(packet),
        { breakdown: packet.breakdown },
        this.#requestOptions(packet)
      );
      return { report: plain(report) };
    }

    async #censusDiff(packet) {
      const { delta } = await this.#analyses.takeCensusDiff(
        pathOf(packet, "first"),
        pathOf(packet, "second"),
        { breakdown: packet.breakdown },
        this.#requestOptions(packet)
      );
      return { report: plain(delta) };
    }

    async #individuals(packet) {
      const result = await this.#analyses.getCensusIndividuals({
        snapshotFilePath: pathOf(packet),
        indices: packet.indices,
        censusBreakdown: packet.censusBreakdown,
        labelBreakdown: packet.labelBreakdown,
        maxRetainingPaths: packet.maxRetainingPaths,
        maxIndividuals: packet.maxIndividuals,
      });
      return plain(result);
    }

    async #computeDominatorTree(packet) {
      return { id: await this.#analyses.computeDominatorTree(pathOf(packet)) };
    }

    async #dominatorTree(packet) {
      const tree = await this.#analyses.getDominatorTree({
        dominatorTreeId: packet.id,
        breakdown: packet.breakdown,
        maxDepth: packet.maxDepth,
        maxSiblings: packet.maxSiblings,
        maxRetainingPaths: packet.maxRetainingPaths,
      });
      return { tree: plain(tree) };
    }

    async #immediatelyDominated(packet) {
      const result = await this.#analyses.getImmediatelyDominated({
        dominatorTreeId: packet.id,
        breakdown: packet.breakdown,
        nodeId: packet.nodeId,
        startIndex: packet.startIndex,
        maxCount: packet.maxCount,
        maxRetainingPaths: packet.maxRetainingPaths,
      });
      return plain(result);
    }
  };
}

function server() {
  const { DevToolsServer } = lazy.require("devtools/server/devtools-server");
  if (DevToolsServer.initialized) {
    return DevToolsServer;
  }
  DevToolsServer.init();
  DevToolsServer.registerAllActors();
  const { createRootActor } = lazy.require("moz-src:///mobile/shared/modules/dbg-browser-actors.js");
  DevToolsServer.setRootActor(createRootActor);
  DevToolsServer.allowChromeProcess = true;
  DevToolsServer.chromeWindowType = "navigator:geckoview";
  DevToolsServer.keepAlive = true;
  const { ActorRegistry } = lazy.require("devtools/server/actors/utils/actor-registry");
  const RikkaToolsActor = toolsActorClass();
  ActorRegistry.addGlobalActor({ constructorName: "RikkaToolsActor", constructorFun: RikkaToolsActor }, TOOLS_ACTOR);
  return DevToolsServer;
}

export class RikkaDevTools {
  #connections = new Map();

  start() {
    lazy.EventDispatcher.instance.registerListener(this, EVENTS);
  }

  onEvent(event, data, callback) {
    try {
      switch (event) {
        case "Rikka:DevTools:Connect":
          this.#connect(data?.connection);
          callback?.onSuccess();
          return;
        case "Rikka:DevTools:Send":
          this.#send(data);
          callback?.onSuccess();
          return;
        case "Rikka:DevTools:Disconnect":
          this.#connections.get(data?.connection)?.close();
          callback?.onSuccess();
          return;
      }
    } catch (error) {
      callback?.onError(String(error?.message ?? error));
    }
  }

  #connect(id) {
    if (!Number.isSafeInteger(id) || id < 0 || this.#connections.has(id)) {
      throw new Error("a devtools connection needs a fresh id");
    }
    const transport = server().connectPipe();
    const dispatcher = lazy.EventDispatcher.instance;
    transport.hooks = {
      onPacket: packet => dispatcher.sendRequest("Rikka:DevTools:Packet", { connection: id, packet }),
      onBulkPacket: packet => packet.done(Promise.reject(new Error("bulk packets are not relayed"))),
      onTransportClosed: () => {
        this.#connections.delete(id);
        dispatcher.sendRequest("Rikka:DevTools:Closed", { connection: id });
      },
    };
    this.#connections.set(id, transport);
    transport.ready();
  }

  #send(data) {
    const transport = this.#connections.get(data?.connection);
    if (!transport) {
      throw new Error("no such devtools connection");
    }
    const packet = data.packet;
    if (!packet || typeof packet !== "object" || typeof packet.to !== "string") {
      throw new Error("a packet needs an addressee");
    }
    transport.send(packet);
  }
}
