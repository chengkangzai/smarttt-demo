use laravel::db::Transaction;

/// The airlines Malaysian agencies sell most, and every one the demo's sample flights use.
const AIRLINES: [(&str, &str); 24] = [
    ("Malaysia Airlines", "MH"),
    ("AirAsia", "AK"),
    ("Batik Air Malaysia", "OD"),
    ("Firefly", "FY"),
    ("Singapore Airlines", "SQ"),
    ("Scoot", "TR"),
    ("Qatar Airways", "QR"),
    ("Turkish Airlines", "TK"),
    ("Emirates", "EK"),
    ("Etihad Airways", "EY"),
    ("Vietnam Airlines", "VN"),
    ("China Airlines", "CI"),
    ("EVA Air", "BR"),
    ("Cathay Pacific", "CX"),
    ("Thai Airways", "TG"),
    ("Garuda Indonesia", "GA"),
    ("KLM", "KL"),
    ("Air France", "AF"),
    ("Lufthansa", "LH"),
    ("British Airways", "BA"),
    ("Japan Airlines", "JL"),
    ("All Nippon Airways", "NH"),
    ("Korean Air", "KE"),
    ("Thai AirAsia", "FD"),
];

/// The airports those airlines fly between: (name, city, country, IATA code, time zone).
const AIRPORTS: [(&str, &str, &str, &str, &str); 25] = [
    ("Kuala Lumpur International Airport", "Kuala Lumpur", "Malaysia", "KUL", "Asia/Kuala_Lumpur"),
    ("Penang International Airport", "Penang", "Malaysia", "PEN", "Asia/Kuala_Lumpur"),
    ("Kota Kinabalu International Airport", "Kota Kinabalu", "Malaysia", "BKI", "Asia/Kuching"),
    ("Kuching International Airport", "Kuching", "Malaysia", "KCH", "Asia/Kuching"),
    ("Langkawi International Airport", "Langkawi", "Malaysia", "LGK", "Asia/Kuala_Lumpur"),
    ("Senai International Airport", "Johor Bahru", "Malaysia", "JHB", "Asia/Kuala_Lumpur"),
    ("Changi Airport", "Singapore", "Singapore", "SIN", "Asia/Singapore"),
    ("Suvarnabhumi Airport", "Bangkok", "Thailand", "BKK", "Asia/Bangkok"),
    ("Soekarno-Hatta International Airport", "Jakarta", "Indonesia", "CGK", "Asia/Jakarta"),
    ("Ngurah Rai International Airport", "Bali", "Indonesia", "DPS", "Asia/Makassar"),
    ("Noi Bai International Airport", "Hanoi", "Vietnam", "HAN", "Asia/Ho_Chi_Minh"),
    ("Tan Son Nhat International Airport", "Ho Chi Minh City", "Vietnam", "SGN", "Asia/Ho_Chi_Minh"),
    ("Taiwan Taoyuan International Airport", "Taipei", "Taiwan", "TPE", "Asia/Taipei"),
    ("Hong Kong International Airport", "Hong Kong", "Hong Kong", "HKG", "Asia/Hong_Kong"),
    ("Narita International Airport", "Tokyo", "Japan", "NRT", "Asia/Tokyo"),
    ("Incheon International Airport", "Seoul", "South Korea", "ICN", "Asia/Seoul"),
    ("Hamad International Airport", "Doha", "Qatar", "DOH", "Asia/Qatar"),
    ("Dubai International Airport", "Dubai", "United Arab Emirates", "DXB", "Asia/Dubai"),
    ("Zayed International Airport", "Abu Dhabi", "United Arab Emirates", "AUH", "Asia/Dubai"),
    ("Istanbul Airport", "Istanbul", "Turkey", "IST", "Europe/Istanbul"),
    ("Venice Marco Polo Airport", "Venice", "Italy", "VCE", "Europe/Rome"),
    ("Amsterdam Airport Schiphol", "Amsterdam", "Netherlands", "AMS", "Europe/Amsterdam"),
    ("Charles de Gaulle Airport", "Paris", "France", "CDG", "Europe/Paris"),
    ("Heathrow Airport", "London", "United Kingdom", "LHR", "Europe/London"),
    ("Frankfurt Airport", "Frankfurt", "Germany", "FRA", "Europe/Berlin"),
];

/// Two short fixed lists. There are no screens to edit them, so a new airline or airport comes with a migration.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("airlines", |table| {
            table.id();
            table.string("name");
            table.string("iata").unique();
        })
        .await?;
    tx.schema()
        .create("airports", |table| {
            table.id();
            table.string("name");
            table.string("city");
            table.string("country");
            table.string("iata").unique();
            table.string("time_zone");
        })
        .await?;

    for (name, iata) in AIRLINES {
        tx.query("INSERT INTO airlines (name, iata) VALUES (?, ?)")
            .bind(name)
            .bind(iata)
            .statement()
            .await?;
    }
    for (name, city, country, iata, time_zone) in AIRPORTS {
        tx.query("INSERT INTO airports (name, city, country, iata, time_zone) VALUES (?, ?, ?, ?, ?)")
            .bind(name)
            .bind(city)
            .bind(country)
            .bind(iata)
            .bind(time_zone)
            .statement()
            .await?;
    }

    Ok(())
}
