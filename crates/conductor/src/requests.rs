use std::sync::Arc;

use contract::{Answer, Ask, Change, Folder, Request, Tell};
use ports::{Boxes, Media, Store};
use tokio::sync::mpsc::UnboundedSender;

use crate::{Message, State, order::Order};

impl State {
    pub async fn request<S: Store, M: Media, B: Boxes>(
        &mut self,
        screen: u64,
        request: Request,
        store: &S,
        media: Arc<M>,
        boxes: Arc<B>,
        reports: UnboundedSender<Message>,
    ) -> bool {
        let Request { id, ask } = request;
        if let Ask::Hello { device, name } = ask {
            self.hello(screen, id, device, name, boxes.as_ref());
            return false;
        }
        if !self
            .screens
            .get(&screen)
            .is_some_and(|screen| screen.device.is_some())
        {
            self.reply(screen, id, Err("먼저 연결해 주세요".into()));
            return false;
        }
        let result: Result<Answer, String> = match ask {
            ask @ (Ask::Spoken(_) | Ask::Hear { .. } | Ask::Render { .. }) => {
                self.lend(screen, id, ask);
                return false;
            }
            Ask::Disks => {
                tokio::spawn(async move {
                    let result = tokio::task::spawn_blocking(move || Answer::Disks(media.disks()))
                        .await
                        .map_err(|error| error.to_string());
                    let _ = reports.send(Message::Response(screen, id, result));
                });
                return false;
            }
            Ask::Browse { place, skip, to } => {
                let to = to.unwrap_or_else(|| self.settings.language.clone());
                tokio::spawn(async move {
                    let result = tokio::task::spawn_blocking(move || {
                        media
                            .browse(&place, skip, &to)
                            .map(|(rows, more)| Answer::List { rows, more })
                    })
                    .await
                    .unwrap_or_else(|error| Err(error.to_string()));
                    let _ = reports.send(Message::Response(screen, id, result));
                });
                return false;
            }
            Ask::Order {
                targets,
                todo,
                redo,
                from,
                to,
            } => {
                let mut order = Order {
                    targets,
                    todo,
                    redo,
                    from,
                    to: to.unwrap_or_else(|| self.settings.language.clone()),
                    translate: false,
                };
                match self.check_order(&mut order, boxes.as_ref()) {
                    Ok(()) => {
                        tokio::spawn(async move {
                            let asked = order.clone();
                            let looked = tokio::task::spawn_blocking(move || {
                                let found = media.survey(&asked.targets, &asked.from, &asked.to);
                                (found, boxes.models())
                            })
                            .await;
                            let (found, models) = looked.unwrap_or_else(|error| {
                                (Err(error.to_string()), Default::default())
                            });
                            let _ =
                                reports.send(Message::Ordered(screen, id, order, found, models));
                        });
                        return false;
                    }
                    Err(reason) => Err(reason),
                }
            }
            Ask::Pause(_)
            | Ask::Resume(_)
            | Ask::Cancel(_)
            | Ask::First(_)
            | Ask::Retry(_)
            | Ask::Skip(_) => self.control(&ask, store).map(|()| Answer::Done),
            Ask::Allow { device } => self
                .allow(device, store, media.as_ref(), boxes.as_ref())
                .map(|()| Answer::Done),
            Ask::Forget { device } => {
                let mut settings = self.settings.clone();
                crate::screens::settings_forget(&mut settings, &device);
                let result = self.persist_settings(settings, store, media.as_ref(), boxes.as_ref());
                let forgotten = result.is_ok();
                self.reply(screen, id, result.map(|()| Answer::Done));
                if forgotten {
                    // 보내는 길을 버리면 그 기기의 연결이 닫힌다.
                    self.screens
                        .retain(|_, connection| connection.device.as_ref() != Some(&device));
                }
                return false;
            }
            Ask::AddFolder { path } => {
                let mut settings = self.settings.clone();
                if let Some(folder) = settings.folders.iter().find(|folder| folder.path == path) {
                    Ok(Answer::Folder(folder.id))
                } else {
                    let folder_id = settings
                        .folders
                        .iter()
                        .map(|folder| folder.id)
                        .max()
                        .unwrap_or(0)
                        + 1;
                    settings.folders.push(Folder {
                        id: folder_id,
                        path,
                    });
                    self.persist_settings(settings, store, media.as_ref(), boxes.as_ref())
                        .map(|()| Answer::Folder(folder_id))
                }
            }
            Ask::RemoveFolder { id } => {
                let mut settings = self.settings.clone();
                settings.folders.retain(|folder| folder.id != id);
                let inside: Vec<_> = self
                    .queue
                    .works
                    .iter()
                    .map(|work| work.video.clone())
                    .filter(|video| video.0 == id)
                    .collect();
                for video in inside {
                    self.remove(&video, true);
                }
                self.queue.made.retain(|video| video.0 != id);
                let _ = self.save_queue(store);
                self.persist_settings(settings, store, media.as_ref(), boxes.as_ref())
                    .map(|()| Answer::Done)
            }
            Ask::MoveFolder { id, path } => {
                let mut settings = self.settings.clone();
                if let Some(folder) = settings.folders.iter_mut().find(|folder| folder.id == id) {
                    folder.path = path;
                    self.persist_settings(settings, store, media.as_ref(), boxes.as_ref())
                        .map(|()| Answer::Done)
                } else {
                    Err("폴더가 없습니다".into())
                }
            }
            Ask::Download(names) => match &self.models.unfit {
                Some(why) => Err(why.clone()),
                None => self.begin(names, store, boxes).map(|()| Answer::Done),
            },
            Ask::StopDownload => {
                self.settings.fetching.clear();
                self.end_download(store).await.map(|()| Answer::Done)
            }
            Ask::DropModel(name) => {
                let dropped = boxes.drop_model(&name);
                self.look_again();
                dropped.map(|()| Answer::Done)
            }
            Ask::Set(Change::Models(_)) if self.download.is_some() => {
                Err("받거나 옮기는 동안에는 모델 폴더를 바꿀 수 없습니다".into())
            }
            Ask::Set(change) => self
                .change(change, store, media.as_ref(), boxes)
                .map(|()| Answer::Done),
            Ask::AddModel(text) => match &self.models.unfit {
                Some(why) => Err(why.clone()),
                None => {
                    // 모델 저장소에 묻는 동안 고리를 잡지 않는다.
                    tokio::spawn(async move {
                        let added = boxes.add_model(&text).await;
                        let _ = reports.send(Message::Added(screen, id, added));
                    });
                    return false;
                }
            },
            Ask::Quit => {
                self.reply(screen, id, Ok(Answer::Done));
                return true;
            }
            Ask::Hello { .. } => unreachable!(),
        };
        self.reply(screen, id, result);
        false
    }

    /// 설정 하나를 바꾸고 따라오는 일을 한다.
    fn change<S: Store, M: Media, B: Boxes>(
        &mut self,
        change: Change,
        store: &S,
        media: &M,
        boxes: Arc<B>,
    ) -> Result<(), String> {
        let model = matches!(change, Change::Listen(_) | Change::Translate(_));
        let reload = matches!(
            change,
            Change::Listen(_) | Change::Translate(_) | Change::Engine(_) | Change::Models(_)
        );
        let yields = matches!(change, Change::YieldCard(_));
        let old = self.settings.clone();
        let mut settings = old.clone();
        crate::queue::changed(&mut settings, change);
        let result = self.persist_settings(settings, store, media, boxes.as_ref());
        if result.is_ok() && reload {
            self.force_unload = true;
            self.forget_failures();
            self.look.unknown = true;
            self.look_again();
        }
        if result.is_ok() && yields {
            self.rest(self.game && self.settings.yield_card);
        }
        if result.is_ok() && model {
            // 고를 수 있는 말은 전체 모습에만 있다.
            self.broadcast(Tell::Overview(self.overview(boxes.as_ref())));
        }
        if old.models != self.settings.models {
            self.move_models(old, boxes);
        }
        result
    }

    /// 더한 모델은 곧바로 쓰는 번역 AI 로 고르고 받는다.
    pub fn added<S: Store, M: Media, B: Boxes>(
        &mut self,
        added: Result<String, String>,
        store: &S,
        media: &M,
        boxes: Arc<B>,
    ) -> Result<Answer, String> {
        let name = added?;
        self.change(Change::Translate(name.clone()), store, media, boxes.clone())?;
        self.begin(vec![name], store, boxes)?;
        Ok(Answer::Done)
    }

    pub fn response(&self, screen: u64, id: u64, result: Result<Answer, String>) {
        if self
            .screens
            .get(&screen)
            .is_some_and(|connection| connection.device.is_some())
        {
            self.send(screen, Tell::Reply { id, result });
        }
    }
}
