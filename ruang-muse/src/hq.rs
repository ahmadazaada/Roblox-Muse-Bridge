use crate::store::Result;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Chat,
    Task,
    Stock,
    Skill,
    Poll,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: Uuid,
    pub kind: Kind,
    pub room: String,
    pub title: String,
    pub text: String,
    pub owner: String,
    pub status: String,
    pub priority: String,
    pub created: String,
    pub options: Vec<String>,
    pub votes: [Option<usize>; 5],
}

#[derive(Clone, Deserialize)]
pub struct NewItem {
    pub kind: Kind,
    pub room: String,
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Board {
    pub rooms: Vec<String>,
    pub items: Vec<Item>,
    pub deputy: Option<u8>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            rooms: vec!["general".into()],
            items: vec![],
            deputy: None,
        }
    }
}

fn checked(text: &str, max: usize) -> Result<String> {
    if text.trim().is_empty() || text.chars().count() > max {
        return Err("Isi teks dan periksa batas panjangnya.");
    }
    Ok(text.trim().to_owned())
}

impl Board {
    pub fn create_room(&mut self, name: &str) -> Result<()> {
        let name = checked(name, 40)?;
        if self.rooms.len() >= 15 || self.rooms.contains(&name) {
            return Err("Nama ruang sudah ada atau batas 15 ruang tercapai.");
        }
        self.rooms.push(name);
        Ok(())
    }

    pub fn edit_room(&mut self, room: &str, name: Option<&str>) -> Result<()> {
        if room == "general" {
            return Err("Ruang utama dilindungi.");
        }
        let index = self
            .rooms
            .iter()
            .position(|s| s == room)
            .ok_or("Ruang tidak tersedia.")?;
        if let Some(name) = name {
            let name = checked(name, 40)?;
            if self.rooms.contains(&name) {
                return Err("Nama ruang sudah dipakai.");
            }
            for item in self.items.iter_mut().filter(|i| i.room == room) {
                item.room = name.clone();
            }
            self.rooms[index] = name;
        } else {
            if self.items.iter().any(|i| i.room == room) {
                return Err("Ruang harus kosong.");
            }
            self.rooms.remove(index);
        }
        Ok(())
    }

    pub fn add(&mut self, data: NewItem) -> Result<Item> {
        if self.items.len() >= 250 {
            return Err("Papan penuh. Hapus entri lama untuk menambah entri.");
        }
        if !self.rooms.contains(&data.room) {
            return Err("Ruang tidak tersedia.");
        }
        let title = checked(
            &data.title,
            if data.kind == Kind::Chat { 2000 } else { 140 },
        )?;
        if data.owner.chars().count() > 40 || data.text.chars().count() > 4000 {
            return Err("Nama atau catatan terlalu panjang.");
        }
        if data.kind == Kind::Skill {
            checked(&data.text, 4000)?;
            if self
                .items
                .iter()
                .any(|i| i.kind == Kind::Skill && i.title.eq_ignore_ascii_case(&title))
            {
                return Err("Nama skill sudah dipakai.");
            }
        }
        if data.kind == Kind::Poll {
            if !(2..=6).contains(&data.options.len())
                || data.options.iter().any(|o| checked(o, 80).is_err())
            {
                return Err("Gunakan 2–6 pilihan yang berbeda.");
            }
        } else if !data.options.is_empty() {
            return Err("Pilihan hanya tersedia untuk jajak pendapat.");
        }
        let status = match data.kind {
            Kind::Task => "todo",
            Kind::Poll => "open",
            Kind::Stock if data.status == "review" => "review",
            Kind::Stock => "draft",
            _ => "",
        };
        let priority = match data.priority.as_str() {
            "low" => "low",
            "high" => "high",
            "" | "normal" => "normal",
            _ => return Err("Prioritas tidak valid."),
        };
        let item = Item {
            id: Uuid::new_v4(),
            kind: data.kind,
            room: data.room,
            title,
            text: data.text.trim().into(),
            owner: data.owner.trim().into(),
            status: status.into(),
            priority: priority.into(),
            created: crate::engine::clock().format("%d/%m %H:%M").to_string(),
            options: data.options,
            votes: [None; 5],
        };
        self.items.insert(0, item.clone());
        Ok(item)
    }

    pub fn change(&mut self, id: Uuid, status: &str) -> Result<()> {
        let row = self
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or("Entri tidak tersedia.")?;
        let valid = match row.kind {
            Kind::Task => matches!(status, "todo" | "doing" | "done"),
            Kind::Stock => matches!(status, "draft" | "review" | "approved" | "published"),
            Kind::Poll => status == "closed",
            _ => false,
        };
        if !valid {
            return Err("Status tidak tersedia.");
        }
        row.status = status.into();
        Ok(())
    }

    pub fn vote(&mut self, id: Uuid, slot: u8, choice: usize) -> Result<()> {
        let row = self
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or("Entri tidak tersedia.")?;
        if row.kind != Kind::Poll
            || row.status != "open"
            || !(1..=5).contains(&slot)
            || choice >= row.options.len()
        {
            return Err("Pilihan tidak tersedia.");
        }
        row.votes[usize::from(slot - 1)] = Some(choice);
        Ok(())
    }
}

#[test]
fn board_enforces_rooms_votes_and_stages() {
    let mut b = Board::default();
    let mut row = NewItem {
        room: "team".into(),
        title: "Topik".into(),
        kind: Kind::Poll,
        text: String::new(),
        owner: String::new(),
        status: String::new(),
        priority: String::new(),
        options: vec!["A".into(), "B".into()],
    };
    assert!(b.add(row.clone()).is_err());
    b.create_room("team").unwrap();
    let id = b.add(row.clone()).unwrap().id;
    b.vote(id, 1, 1).unwrap();
    assert!(b.vote(id, 0, 0).is_err());
    b.change(id, "closed").unwrap();
    assert!(b.vote(id, 1, 0).is_err());
    row.kind = Kind::Task;
    row.options.clear();
    let task = b.add(row).unwrap();
    assert!(b.change(task.id, "published").is_err());
    b.change(task.id, "done").unwrap();
    assert!(b.edit_room("general", None).is_err());
    assert!(b.edit_room("team", None).is_err());
    b.edit_room("team", Some("baru")).unwrap();
    assert!(b.items.iter().all(|i| i.room == "baru"));
    b.create_room("kosong").unwrap();
    b.edit_room("kosong", None).unwrap();
}
