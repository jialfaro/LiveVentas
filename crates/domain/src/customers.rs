//! Identidad comercial de un cliente dentro de su tienda.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    TikTok,
    Instagram,
    WhatsApp,
    Manual,
}

impl Channel {
    pub fn new(value: &str) -> Result<Self, InvalidCustomer> {
        match value {
            "TIKTOK" => Ok(Self::TikTok),
            "INSTAGRAM" => Ok(Self::Instagram),
            "WHATSAPP" => Ok(Self::WhatsApp),
            "MANUAL" => Ok(Self::Manual),
            _ => Err(InvalidCustomer),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TikTok => "TIKTOK",
            Self::Instagram => "INSTAGRAM",
            Self::WhatsApp => "WHATSAPP",
            Self::Manual => "MANUAL",
        }
    }
}

#[derive(Debug)]
pub struct InvalidCustomer;

#[derive(Clone)]
pub struct CustomerInput {
    channel: Channel,
    handle: String,
    name: Option<String>,
    contact: Option<String>,
}

impl CustomerInput {
    pub fn new(
        channel: &str,
        handle: &str,
        name: Option<&str>,
        contact: Option<&str>,
    ) -> Result<Self, InvalidCustomer> {
        Ok(Self {
            channel: Channel::new(channel)?,
            handle: normalize_handle(handle)?,
            name: name.map(|value| label(value, 120)).transpose()?,
            contact: contact.map(|value| label(value, 80)).transpose()?,
        })
    }

    pub fn channel(&self) -> Channel {
        self.channel
    }
    pub fn handle(&self) -> &str {
        &self.handle
    }
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
    pub fn contact(&self) -> Option<&str> {
        self.contact.as_deref()
    }
}

pub fn normalize_handle(value: &str) -> Result<String, InvalidCustomer> {
    let value = label(value, 80)?.to_lowercase();
    if value.chars().count() > 80 {
        return Err(InvalidCustomer);
    }
    Ok(value)
}

fn label(value: &str, max: usize) -> Result<String, InvalidCustomer> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max || value.chars().any(char::is_control) {
        return Err(InvalidCustomer);
    }
    Ok(value.to_owned())
}
