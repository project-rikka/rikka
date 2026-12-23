#![allow(
    clippy::all,
    dead_code,
    unreachable_pub,
    reason = "generated from the protocol definitions"
)]

pub(crate) mod google {
    pub(crate) mod bytestream {
        tonic::include_proto!("google.bytestream");
    }
    pub(crate) mod longrunning {
        tonic::include_proto!("google.longrunning");
    }
    pub(crate) mod rpc {
        tonic::include_proto!("google.rpc");
    }
    pub(crate) mod api {
        tonic::include_proto!("google.api");
    }
}

pub(crate) mod build {
    pub(crate) mod bazel {
        pub(crate) mod semver {
            tonic::include_proto!("build.bazel.semver");
        }
        pub(crate) mod remote {
            pub(crate) mod execution {
                pub(crate) mod v2 {
                    tonic::include_proto!("build.bazel.remote.execution.v2");
                }
            }
        }
    }
}

pub(crate) use build::bazel::remote::execution::v2 as reapi;
