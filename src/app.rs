use std::sync::Arc;

use axum::{Json, Router, extract::State, routing::get};
use tokio::sync::watch;
use tower_http::trace::{DefaultMakeSpan, DefaultOnRequest, DefaultOnResponse, TraceLayer};

use crate::presence::PresenceSnapshot;

pub fn router(presence_rx: watch::Receiver<PresenceSnapshot>) -> Router {
    Router::new()
        .route("/", get(get_presence))
        .route("/presence", get(get_presence))
        .route("/health", get(health))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(DefaultMakeSpan::new().level(tracing::Level::INFO))
                .on_request(DefaultOnRequest::new().level(tracing::Level::INFO))
                .on_response(DefaultOnResponse::new().level(tracing::Level::INFO)),
        )
        .with_state(Arc::new(AppState { presence_rx }))
}

struct AppState {
    presence_rx: watch::Receiver<PresenceSnapshot>,
}

async fn get_presence(State(state): State<Arc<AppState>>) -> Json<bool> {
    Json(state.presence_rx.borrow().present)
}

async fn health(State(state): State<Arc<AppState>>) -> Json<PresenceSnapshot> {
    Json(state.presence_rx.borrow().clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    #[tokio::test]
    async fn presence_returns_true_when_snapshot_is_present() -> anyhow::Result<()> {
        let (sender, receiver) = watch::channel(PresenceSnapshot {
            present: true,
            known: true,
            last_successful_poll_unix: 123,
        });
        drop(sender);

        let response = router(receiver)
            .oneshot(Request::builder().uri("/presence").body(Body::empty())?)
            .await?;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(to_bytes(response.into_body(), 32).await?.as_ref(), b"true");
        Ok(())
    }

    #[tokio::test]
    async fn presence_returns_json_content_type() -> anyhow::Result<()> {
        let (_, receiver) = watch::channel(PresenceSnapshot::unknown());
        let response = router(receiver)
            .oneshot(Request::builder().uri("/presence").body(Body::empty())?)
            .await?;
        assert_eq!(response.headers()["content-type"], "application/json");
        Ok(())
    }

    #[tokio::test]
    async fn root_returns_presence_for_existing_clients() -> anyhow::Result<()> {
        let (_, receiver) = watch::channel(PresenceSnapshot {
            present: true,
            known: true,
            last_successful_poll_unix: 123,
        });
        let response = router(receiver)
            .oneshot(Request::builder().uri("/").body(Body::empty())?)
            .await?;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(to_bytes(response.into_body(), 32).await?.as_ref(), b"true");
        Ok(())
    }

    #[tokio::test]
    async fn presence_returns_false_when_snapshot_is_unknown() -> anyhow::Result<()> {
        let (_, receiver) = watch::channel(PresenceSnapshot::unknown());
        let response = router(receiver)
            .oneshot(Request::builder().uri("/presence").body(Body::empty())?)
            .await?;
        assert_eq!(to_bytes(response.into_body(), 32).await?.as_ref(), b"false");
        Ok(())
    }

    #[tokio::test]
    async fn health_returns_snapshot_metadata() -> anyhow::Result<()> {
        let (_, receiver) = watch::channel(PresenceSnapshot {
            present: true,
            known: true,
            last_successful_poll_unix: 123,
        });
        let response = router(receiver)
            .oneshot(Request::builder().uri("/health").body(Body::empty())?)
            .await?;
        let body = to_bytes(response.into_body(), 256).await?;
        assert_eq!(
            body.as_ref(),
            br#"{"present":true,"known":true,"last_successful_poll_unix":123}"#
        );
        Ok(())
    }

    #[tokio::test]
    async fn unknown_route_returns_not_found() -> anyhow::Result<()> {
        let (_, receiver) = watch::channel(PresenceSnapshot::unknown());
        let response = router(receiver)
            .oneshot(Request::builder().uri("/missing").body(Body::empty())?)
            .await?;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        Ok(())
    }

    #[tokio::test]
    async fn presence_rejects_unsupported_methods() -> anyhow::Result<()> {
        let (_, receiver) = watch::channel(PresenceSnapshot::unknown());
        let response = router(receiver)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/presence")
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        Ok(())
    }

    #[tokio::test]
    async fn presence_reflects_updates_to_shared_state() -> anyhow::Result<()> {
        let (sender, receiver) = watch::channel(PresenceSnapshot::unknown());
        let app = router(receiver);
        let first = app
            .clone()
            .oneshot(Request::builder().uri("/presence").body(Body::empty())?)
            .await?;
        assert_eq!(to_bytes(first.into_body(), 32).await?.as_ref(), b"false");

        sender.send(PresenceSnapshot {
            present: true,
            known: true,
            last_successful_poll_unix: 1,
        })?;
        let second = app
            .oneshot(Request::builder().uri("/presence").body(Body::empty())?)
            .await?;
        assert_eq!(to_bytes(second.into_body(), 32).await?.as_ref(), b"true");
        Ok(())
    }
}
