use pomodorum_domain::*;

use crate::types::*;
use crate::AppService;

impl AppService {
    pub async fn list_categories(&self) -> Result<Vec<Category>, AppError> {
        Ok(self.categories.list_active().await?)
    }

    pub async fn create_category(
        &self,
        name: String,
        color_hex: String,
        default_duration_mins: u16,
    ) -> Result<Category, AppError> {
        let existing = self.categories.list_active().await?;
        let sort_order = i32::try_from(existing.len()).unwrap_or(0);
        let cat = Category::new(
            self.ids.next_category_id(),
            name,
            color_hex,
            default_duration_mins,
            sort_order,
            self.clock.now_utc_ms(),
        )?;
        self.categories.upsert(&cat).await?;
        Ok(cat)
    }

    pub async fn update_category(
        &self,
        id: CategoryId,
        name: String,
        color_hex: String,
        default_duration_mins: u16,
    ) -> Result<Category, AppError> {
        let mut cat = self
            .categories
            .find_by_id(id)
            .await?
            .ok_or(DomainError::NotFound {
                entity: "category",
                id: id.0.to_string(),
            })?;
        cat.update(
            name,
            color_hex,
            default_duration_mins,
            self.clock.now_utc_ms(),
        )?;
        self.categories.upsert(&cat).await?;
        Ok(cat)
    }

    pub async fn archive_category(&self, id: CategoryId) -> Result<(), AppError> {
        self.categories
            .soft_delete(id, self.clock.now_utc_ms())
            .await?;
        Ok(())
    }

    pub async fn get_preferences(&self) -> Result<Preferences, AppError> {
        Ok(self.preferences.load().await?)
    }

    pub async fn update_preferences(
        &self,
        mut prefs: Preferences,
    ) -> Result<Preferences, AppError> {
        validate_duration_mins(prefs.focus_duration_mins)?;
        validate_duration_mins(prefs.short_break_mins)?;
        validate_duration_mins(prefs.long_break_mins)?;
        prefs.sound_volume = prefs.sound_volume.min(100);
        prefs.updated_at_ms = self.clock.now_utc_ms();
        self.preferences.save(&prefs).await?;

        let is_focusing = {
            let guard = self.runtime.lock().await;
            matches!(guard.timer, TimerState::Focusing { .. })
        };
        let _ = self.platform.set_native_audio(
            self.use_native_audio(&prefs) && prefs.sound_enabled,
            prefs.sound_volume,
            prefs.background_sound,
            is_focusing,
        );
        self.refresh_active_blocker().await;
        if !prefs.dnd_enabled {
            let _ = self.platform.set_dnd(false);
        }

        Ok(prefs)
    }
}
