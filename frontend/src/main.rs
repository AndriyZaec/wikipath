use gloo_events::EventListenerOptions;
use gloo_net::http::Request;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element, wasm_bindgen::JsCast};
use yew::prelude::*;

enum HealthState {
    Loading,
    Ready(String),
    Failed(String),
}

enum ArticleState {
    Loading,
    Ready(String),
    Failed(String),
}

impl std::fmt::Display for HealthState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HealthState::Loading => write!(f, "Loading..."),
            HealthState::Ready(text) => write!(f, "{text}"),
            HealthState::Failed(error) => write!(f, "{error}"),
        }
    }
}

impl std::fmt::Display for ArticleState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArticleState::Loading => write!(f, "Loading article..."),
            ArticleState::Ready(html) => {
                let len = html.len();
                write!(f, "Article bytes: {len}")
            }
            ArticleState::Failed(error) => write!(f, "{error}"),
        }
    }
}

async fn request(path: &str) -> Result<String, String> {
    let response = match Request::get(path).send().await {
        Ok(response) => response,
        Err(error) => {
            return Err(format!("Connection failed: {error}"));
        }
    };

    if !response.ok() {
        return Err(format!("HTTP error: {}", response.status()));
    }

    match response.text().await {
        Ok(text) => Ok(text),
        Err(error) => Err(format!("Failed to read response: {error}")),
    }
}

#[function_component(App)]
fn app() -> Html {
    let health = use_state(|| HealthState::Loading);
    let article = use_state(|| ArticleState::Loading);
    let article_ref = use_node_ref();
    let article_title = use_state(String::new);
    let current_page = use_state(|| String::from("Earth"));
    let pending_fragment = use_mut_ref(|| None::<String>);
    let click_listener = use_mut_ref(|| None::<gloo_events::EventListener>);

    {
        let health = health.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match request("/api/health").await {
                    Ok(resp) => health.set(HealthState::Ready(resp)),
                    Err(err) => health.set(HealthState::Failed(err)),
                }
            })
        });
    }

    {
        let article = article.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match request("/api/article/Earth").await {
                    Ok(html) => article.set(ArticleState::Ready(html)),
                    Err(err) => article.set(ArticleState::Failed(err)),
                }
            });
        });
    }

    let on_retry = {
        let health = health.clone();

        Callback::from(move |_event: MouseEvent| {
            health.set(HealthState::Loading);
            let health = health.clone();
            spawn_local(async move {
                match request("/api/health").await {
                    Ok(resp) => health.set(HealthState::Ready(resp)),
                    Err(err) => health.set(HealthState::Failed(err)),
                }
            });
        })
    };

    let on_navigate = {
        let article = article.clone();
        let current_page = current_page.clone();

        Callback::from(move |page: String| {
            let internal_url = format!("/api/article/{}", page);
            let next_page = page;

            let article = article.clone();
            let current_page = current_page.clone();
            article.set(ArticleState::Loading);
            spawn_local(async move {
                match request(&internal_url).await {
                    Ok(html) => {
                        current_page.set(next_page);
                        article.set(ArticleState::Ready(html))
                    }
                    Err(err) => article.set(ArticleState::Failed(err)),
                }
            });
        })
    };

    let on_article_load = {
        let article_ref = article_ref.clone();
        let article_title = article_title.clone();
        let current_page = current_page.clone();
        let click_listener = click_listener.clone();
        let on_navigate = on_navigate.clone();
        let pending_fragment = pending_fragment.clone();

        Callback::from(move |_event: Event| {
            let iframe = article_ref.cast::<web_sys::HtmlIFrameElement>();

            let Some(iframe) = iframe else {
                return;
            };
            let Some(content) = iframe.content_document() else {
                return;
            };
            let on_navigate = on_navigate.clone();
            let loaded_page = (*current_page).clone();
            let click_doc = content.clone();
            let pending_fragment = pending_fragment.clone();
            let listener = gloo_events::EventListener::new_with_options(
                &content,
                "click",
                EventListenerOptions::enable_prevent_default(),
                move |event| {
                    let href = event
                        .target()
                        .and_then(|t| t.dyn_into::<Element>().ok())
                        .and_then(|e| e.closest("a[href]").ok().flatten())
                        .and_then(|e| e.get_attribute("href"));

                    let Some(url) = href else {
                        return;
                    };

                    if !url.contains("http://127.0.0.1:3000/article/") {
                        return;
                    }

                    let Some(url) =
                        url.strip_prefix("http://127.0.0.1:3000/article/")
                    else {
                        return;
                    };

                    if let Some((page, fragment)) = url.split_once('#') {
                        if page == loaded_page {
                            event.prevent_default();
                            let Some(element) =
                                click_doc.get_element_by_id(fragment)
                            else {
                                return;
                            };
                            element.scroll_into_view();
                            return;
                        }
                        event.prevent_default();
                        *pending_fragment.borrow_mut() =
                            Some(fragment.to_string());
                        on_navigate.emit(page.to_string());
                        return;
                    }

                    let next_page = String::from(url);
                    event.prevent_default();

                    on_navigate.emit(next_page);
                },
            );
            *click_listener.borrow_mut() = Some(listener);
            article_title.set(content.title());
        })
    };

    let is_loading = matches!(*health, HealthState::Loading);
    let article_view = match &*article {
        ArticleState::Loading => html! {
            <p>{"Article loading"}</p>
        },
        ArticleState::Ready(html) => html! {
            <>
            <p>{&*article_title}</p>
            <iframe
                srcdoc={html.clone()}
                sandbox="allow-same-origin"
                ref={article_ref}
                onload={on_article_load}
                title={"Wikipedia article"}
                style="width: 100%; height: 70vh;">
            </iframe>
            </>
        },
        ArticleState::Failed(err) => html! {
            <p>{format!("Error fetching article: {}", err)}</p>
        },
    };
    html! {
        <main>
            <h1>{"Wikipath"}</h1>
            <p>{ format!("Backend: {}", &*health) }</p>
            <p>{ "Find your way through Wikipedia" }</p>
            <p>{ format!("Current_page: {}", &*current_page) }</p>
            { article_view }
            <button onclick={on_retry} disabled={is_loading}>{"Retry"}</button>
        </main>
    }
}

fn main() {
    yew::Renderer::<App>::new().render();
}
