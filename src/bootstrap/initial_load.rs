//! 首屏数据加载：连接 Docker + 并发拉四类列表 + inspect 第一个容器填充详情面板。

use std::sync::atomic::Ordering;

use crate::docker::{
    attach_container_refs, inspect_container, list_containers, list_networks, list_volumes,
    with_timeout,
};
use crate::models::Msg;
use crate::ui_state::SharedState;

/// 首屏：连接 Docker + 并发拉四类列表 + inspect 第一个容器填充详情面板
///
/// 列表拿到后**立刻补一轮 stats 采样**：否则首帧 CPU / 内存要等
/// 「6s interval + 首次双采样」共 12s 才有值（用户看到的是开机后近一分钟数据不准）。
/// 非流式 stats 自带 pre 帧 → 这一轮就能算出真实 CPU%。
pub fn spawn_initial_load(state: &SharedState) {
    let Ok(s) = state.lock() else {
        crate::lock::poison("bootstrap::spawn_initial_load");
        return;
    };
    let tx = s.tx.clone();
    let rt = s.rt.handle().clone();
    let generation = s.host_generation.clone();
    let my_gen = generation.load(Ordering::Acquire);
    drop(s);
    // 版本查询独立任务：慢/失败都不拖首屏列表（失败路径只显示占位符）
    let (tx_v, rt_v, gen_v) = (tx.clone(), rt.clone(), generation.clone());
    rt_v.spawn(async move {
        let res = with_timeout(crate::docker::version()).await;
        if gen_v.load(Ordering::Acquire) == my_gen {
            let _ = tx_v.send(Msg::DockerVersion(res));
        }
    });
    rt.spawn(async move {
        let _ = crate::docker::connect();
        // 首屏按「先容器、立刻上屏，再拉其余三路」的顺序走，理由有两个：
        // 1. 容器行是首屏最要紧的内容：`/containers/json` 只要约 34ms，
        //    而 `/images/json`（61 镜像）要 90–150ms——用 join! 等全到齐，
        //    容器行就被镜像拖到 181–209ms 才上屏；
        // 2. bollard 的 `Docker` 是共享的 `Arc<Transport>`，HTTP/1.1 keep-alive
        //    同一连接上的请求是**串行**的，谁先发谁先拿连接。反过来让镜像先发
        //    （例如四个 tokio task 各自 fire），容器行反而被拖到约 275ms。
        // 镜像的「被几个容器引用」需要容器列表：这里直接用刚拿到的 `shared`，
        // 不必为此再请求一次，也不必让容器行等镜像。
        let c_res = with_timeout(list_containers(true)).await;
        if generation.load(Ordering::Acquire) != my_gen {
            return;
        }
        let first_id = c_res
            .as_ref()
            .ok()
            .and_then(|list| list.first().map(|c| c.id.clone()));
        // 首屏立即采样所需的容器 id（只采运行中的）
        let stats_ids: Vec<String> = c_res
            .as_ref()
            .map(|list| {
                list.iter()
                    .filter(|c| c.is_running())
                    .map(|c| c.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        let shared = c_res.clone().unwrap_or_default();
        let _ = tx.send(Msg::Containers(c_res));

        let (i_raw, n_res, v_res) = futures::join!(
            with_timeout(crate::docker::list_images_raw()),
            with_timeout(list_networks()),
            with_timeout(list_volumes()),
        );
        if generation.load(Ordering::Acquire) != my_gen {
            return;
        }
        let i_res = i_raw.map(|mut imgs| {
            attach_container_refs(&mut imgs, &shared);
            imgs
        });
        let _ = tx.send(Msg::Images(i_res));
        let _ = tx.send(Msg::Networks(n_res));
        let _ = tx.send(Msg::Volumes(v_res));
        // 首屏立即采样：运行中容器的 CPU / 内存 / 网络这一轮就有值
        let batch = crate::docker::sample_all(&stats_ids, false).await;
        if generation.load(Ordering::Acquire) != my_gen {
            return;
        }
        if !batch.is_empty() {
            let _ = tx.send(Msg::StatsBatch(batch));
        }
        if let Some(id) = first_id {
            if let Ok(detail) = with_timeout(inspect_container(&id)).await {
                if generation.load(Ordering::Acquire) == my_gen {
                    let _ = tx.send(Msg::ContainerDetail(Ok(detail)));
                }
            }
        }
    });
}
